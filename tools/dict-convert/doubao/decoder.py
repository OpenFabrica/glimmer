"""豆包 type 11001 音节表、type 11002 主拼音词库的只读解码。"""

from pathlib import Path
import re
import struct


def require(condition, message):
    if not condition:
        raise ValueError(message)


def header(data, kind, count):
    require(len(data) >= count * 4, "truncated header")
    fields = struct.unpack_from(f"<{count}I", data)
    require(fields[0] == kind, f"expected format {kind}, got {fields[0]}")
    require(fields[2] == count * 4, "unsupported header size")
    require(fields[3] == len(data), "file size mismatch")
    return fields


def section(data, offset, size):
    require(0 <= offset <= len(data) and 0 <= size <= len(data) - offset,
            "section outside file")
    return memoryview(data)[offset:offset + size]


def walk(nodes, value_count):
    """遍历带尾哨兵的紧凑 trie；每个节点的范围以其后继节点为界。"""
    require(len(nodes) >= 2, "missing root or sentinel")
    require(nodes[0][1:] == (1, 0), "unsupported trie root")
    require(nodes[-1][1:] == (len(nodes) - 1, value_count), "invalid sentinel")
    seen = bytearray(len(nodes))
    stack = [(0, ())]
    while stack:
        index, path = stack.pop()
        require(index < len(nodes) - 1 and not seen[index], "invalid trie graph")
        seen[index] = 1
        _, first, value = nodes[index]
        _, end, limit = nodes[index + 1]
        require(first <= end <= len(nodes) - 1, "invalid child range")
        require(value <= limit <= value_count, "invalid value range")
        yield path, value, limit
        for child in reversed(range(first, end)):
            stack.append((child, path + (nodes[child][0],)))
    require(sum(seen) == len(nodes) - 1, "unreachable trie nodes")


def syllables(data):
    fields = header(data, 11001, 16)
    require(fields[6] == fields[4] * 5, "invalid syllable nodes size")
    require(fields[9] == fields[7] * 13, "invalid syllable values size")
    nodes = list(struct.iter_unpack("<BHH", section(data, fields[5], fields[6])))
    values = section(data, fields[8], fields[9])
    aliases = {}
    for path, first, end in walk(nodes, fields[7]):
        for index in range(first, end):
            record = values[index * 13:(index + 1) * 13]
            kind = struct.unpack_from("<I", record)[0]
            if kind in (1, 2, 3) and record[4:7] == b"\0\0\0":
                ident = struct.unpack_from("<H", record, 7)[0]
                spelling = bytes(path).decode("ascii")
                require(re.fullmatch("[a-z]+|[A-Z0-9]", spelling), "invalid syllable spelling")
                aliases.setdefault(ident, set()).add(spelling)
    require(aliases, "no normal syllables")
    # ju / jv 等同 ID；优先选普通拼音的 u 写法，lü / nü 保留 v。
    canonical = {ident: min(names, key=lambda s: (bool(re.match("[jqxy].*v", s)), s))
                 for ident, names in aliases.items()}
    return canonical, aliases


def records(data, canonical):
    """产出 (词, 拼音, 原始 u16 代价, 原始 u32 属性, 音节 ID 元组)。"""
    fields = header(data, 11002, 12)
    require(fields[6] == fields[4] * 10, "invalid dictionary nodes size")
    require(fields[5] == fields[2] and fields[8] == fields[5] + fields[6]
            and fields[10] == fields[8] + fields[9]
            and fields[10] + fields[11] == len(data), "non-contiguous dictionary sections")
    nodes = list(struct.iter_unpack("<HII", section(data, fields[5], fields[6])))
    values = section(data, fields[8], fields[9])
    extra = section(data, fields[10], fields[11])
    require(len(extra) >= 56, "truncated inner dictionary")
    inner = struct.unpack_from("<14I", extra)
    chars_data = section(extra, inner[13], inner[12] * 4)
    chars = [code for code, _ in struct.iter_unpack("<HH", chars_data)]
    groups = 0
    for ids, first, end in walk(nodes, len(values)):
        groups += first < end
        require(all(ident in canonical for ident in ids), "unknown syllable ID")
        pinyin = " ".join(canonical[ident] for ident in ids)
        pos = first
        while pos < end:
            require(pos + 8 <= end, "truncated word header")
            cost, attributes, size = struct.unpack_from("<HIH", values, pos)
            pos += 8
            require(size > 0 and size % 2 == 0 and pos + size <= end,
                    "invalid word indices size")
            indices = struct.unpack_from(f"<{size // 2}H", values, pos)
            pos += size
            require(all(i < len(chars) for i in indices), "invalid character index")
            text = struct.pack(f"<{len(indices)}H", *(chars[i] for i in indices)).decode("utf-16le")
            require(pinyin and text and not any(c in text for c in "\t\r\n\0"),
                    "word cannot be represented in TSV")
            yield text, pinyin, cost, attributes, ids
    require(groups == fields[7], "dictionary group count mismatch")


def find_resource(root: Path, kind: int):
    found = []
    for path in sorted(root.iterdir()):
        if path.is_file():
            with path.open("rb") as stream:
                prefix = stream.read(4)
            if len(prefix) == 4 and struct.unpack("<I", prefix)[0] == kind:
                found.append(path)
    require(len(found) == 1, f"expected one resource of type {kind}, found {len(found)}")
    return found[0]
