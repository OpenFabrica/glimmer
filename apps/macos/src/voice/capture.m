// 麦克风与 PCM 转换的薄桥。所有回调在锁内交给 Rust，close 返回后不再访问 Rust 上下文。
#import <AVFoundation/AVFoundation.h>
#import <Foundation/Foundation.h>
#include <math.h>

typedef void (*GlimmerAudioCallback)(void *, int, const uint8_t *, size_t);

@interface GlimmerAudioCapture : NSObject {
    AVAudioEngine *_engine;
    AVAudioConverter *_converter;
    NSLock *_lock;
    GlimmerAudioCallback _callback;
    void *_context;
    BOOL _closed;
    BOOL _tapped;
}
- (instancetype)initWithCallback:(GlimmerAudioCallback)callback context:(void *)context;
- (void)start;
- (void)startEngine;
- (void)close;
@end

@implementation GlimmerAudioCapture
- (instancetype)initWithCallback:(GlimmerAudioCallback)callback context:(void *)context {
    self = [super init];
    if (self) {
        _lock = [NSLock new];
        _callback = callback;
        _context = context;
    }
    return self;
}
- (void)emit:(int)kind bytes:(const uint8_t *)bytes length:(size_t)length {
    [_lock lock];
    if (!_closed && _callback) _callback(_context, kind, bytes, length);
    [_lock unlock];
}
- (void)fail:(NSString *)message {
    NSData *bytes = [message dataUsingEncoding:NSUTF8StringEncoding];
    [self emit:2 bytes:bytes.bytes length:bytes.length];
}
- (void)start {
    AVAuthorizationStatus status = [AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio];
    if (status == AVAuthorizationStatusNotDetermined) {
        [AVCaptureDevice requestAccessForMediaType:AVMediaTypeAudio completionHandler:^(BOOL granted) {
            dispatch_async(dispatch_get_main_queue(), ^{
                if (granted) [self startEngine];
                else [self fail:@"麦克风权限未允许，请在系统设置的隐私与安全性中开启"];
            });
        }];
    } else if (status == AVAuthorizationStatusAuthorized) {
        [self startEngine];
    } else {
        [self fail:@"麦克风权限未允许，请在系统设置的隐私与安全性中开启"];
    }
}
- (void)startEngine {
    [_lock lock];
    BOOL closed = _closed;
    [_lock unlock];
    if (closed) return;
    _engine = [AVAudioEngine new];
    AVAudioInputNode *input = _engine.inputNode;
    AVAudioFormat *source = [input outputFormatForBus:0];
    if (!source.channelCount || source.sampleRate <= 0) {
        [self fail:@"没有可用的麦克风"];
        return;
    }
    AVAudioFormat *target = [[AVAudioFormat alloc] initWithCommonFormat:AVAudioPCMFormatInt16 sampleRate:16000 channels:1 interleaved:YES];
    _converter = [[AVAudioConverter alloc] initFromFormat:source toFormat:target];
    if (!_converter) {
        [self fail:@"无法转换麦克风音频格式"];
        return;
    }
    __weak GlimmerAudioCapture *weakSelf = self;
    // 保留 macOS 10.15 起可用的录音接口；新替代方法只在 macOS 27 起可用。
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
    [input installTapOnBus:0 bufferSize:1024 format:source block:^(AVAudioPCMBuffer *buffer, AVAudioTime *when) {
        (void)when;
        GlimmerAudioCapture *capture = weakSelf;
        if (!capture) return;
        AVAudioFrameCount capacity = (AVAudioFrameCount)ceil(buffer.frameLength * 16000.0 / source.sampleRate) + 64;
        AVAudioPCMBuffer *output = [[AVAudioPCMBuffer alloc] initWithPCMFormat:target frameCapacity:capacity];
        __block BOOL consumed = NO;
        NSError *error = nil;
        AVAudioConverterOutputStatus result = [capture->_converter convertToBuffer:output error:&error withInputFromBlock:^AVAudioBuffer *(AVAudioPacketCount packets, AVAudioConverterInputStatus *status) {
            (void)packets;
            if (consumed) { *status = AVAudioConverterInputStatus_NoDataNow; return nil; }
            consumed = YES;
            *status = AVAudioConverterInputStatus_HaveData;
            return buffer;
        }];
        if (result == AVAudioConverterOutputStatus_Error) {
            [capture fail:@"麦克风音频转换失败"];
            return;
        }
        if (output.frameLength) [capture emit:1 bytes:(const uint8_t *)output.int16ChannelData[0] length:output.frameLength * 2];
    }];
#pragma clang diagnostic pop
    _tapped = YES;
    NSError *error = nil;
    [_engine prepare];
    if (![_engine startAndReturnError:&error]) {
        [self fail:@"无法启动麦克风，请检查设备是否可用"];
        return;
    }
    [self emit:0 bytes:NULL length:0];
}
- (void)close {
    [_lock lock];
    _closed = YES;
    _callback = NULL;
    _context = NULL;
    [_lock unlock];
    if (_tapped) { [_engine.inputNode removeTapOnBus:0]; _tapped = NO; }
    [_engine stop];
}
@end

void *glimmer_audio_start(GlimmerAudioCallback callback, void *context) {
    GlimmerAudioCapture *capture = [[GlimmerAudioCapture alloc] initWithCallback:callback context:context];
    [capture start];
    return (__bridge_retained void *)capture;
}

void glimmer_audio_stop(void *pointer) {
    GlimmerAudioCapture *capture = (__bridge_transfer GlimmerAudioCapture *)pointer;
    [capture close];
}
