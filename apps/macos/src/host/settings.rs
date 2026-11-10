//! 菜单与偏好设置窗口的动作：只改 config.toml（或触发一次性操作），改完由 apply_config 统一生效。

use super::Host;
use super::diagnostics::{copy_to_pasteboard, open_with_system};
use crate::app::logging;
use crate::menubar::MenuAction;
use crate::preferences::{DEFAULT_FONT_LABEL, Setting, SettingValue, WUBI_VARIANTS};
use glimmer_core::{FuzzyRules, ModeKeys};
use glimmer_platform::{
    CandidateRenderer, DEFAULT_ENGLISH_CANDIDATES_OFF, KeyCombo, LEARNING_LANGUAGE_OFF, LayoutMode,
    LogLevel, ModeSwitch, Modifiers, PAGE_KEY_OPTIONS, PreeditMode, Scheme, ShortcutConfig,
    ThemeMode,
};

impl Host {
    /// 写短语前读取文件；外部规则有变化时同步列表并请用户重新确认。
    fn phrases_are_current(&mut self) -> bool {
        let Some(path) = self.settings.path() else {
            return false;
        };
        match glimmer_platform::Config::load(path) {
            Ok(latest) if latest.custom_phrases == self.settings.config().custom_phrases => true,
            Ok(_) => {
                self.settings.reload();
                self.apply_config(false);
                let message = "规则已在其他地方修改，请重新确认后操作。";
                self.preferences.set_phrase_error(message);
                self.preferences.set_status(message);
                false
            }
            Err(error) => {
                self.preferences.set_phrase_error(&error.to_string());
                self.preferences.set_status(&error.to_string());
                false
            }
        }
    }

    /// 表格中的启用开关只修改所选规则。
    pub fn set_phrase_enabled(&mut self, index: usize, enabled: bool) {
        if !self.phrases_are_current() {
            return;
        }
        let mut phrases = self.settings.config().custom_phrases.clone();
        let Some(phrase) = phrases.get_mut(index) else {
            return;
        };
        phrase.enabled = enabled;
        let Some(path) = self.settings.path() else {
            return;
        };
        let result = glimmer_platform::Config::set_custom_phrases(path, &phrases);
        self.settings.reload();
        self.apply_config(false);
        if let Err(error) = result {
            self.preferences.set_status(&error);
        }
    }

    /// 菜单动作。开关类先落盘再热加载，菜单勾选状态永远来自文件里的值。
    pub fn perform(&mut self, action: MenuAction) {
        tracing::info!(?action, "菜单");
        match action {
            MenuAction::ToggleCloud => {
                let on = !self.settings.config().predict.enabled;
                if self.settings.set_bool("predict", "enabled", on) {
                    self.apply_config(false);
                }
            }
            // 与快捷键同一个入口；正在组的英文词留给下一键原样上屏（见 toggle_english_assist）
            MenuAction::ToggleEnglishAssist => {
                self.toggle_english_assist();
            }
            MenuAction::ToggleFuzzy(index) => {
                let name = FuzzyRules::NAMES[index];
                let on = !self.settings.config().fuzzy.is_on(name);
                if self.settings.set_bool("fuzzy", name, on) {
                    self.apply_config(false);
                }
            }
            MenuAction::OpenPreferences => {
                self.preferences.sync_usage(
                    &self.engine.usage_summary(),
                    &self.engine.vocabulary_summary(),
                    self.learning_language,
                );
                self.preferences.sync_cloud_usage(self.quota.this_month());
                self.preferences.show();
            }
            MenuAction::OpenLogs => {
                if let Some(dir) = logging::log_dir() {
                    open_with_system(&[&dir.to_string_lossy()]);
                }
            }
            MenuAction::CheckUpdate => {
                self.preferences.select_page(crate::preferences::ABOUT_PAGE);
                self.preferences.show();
                self.start_update_check(true);
            }
        }
    }

    /// 设置窗口里改了一个控件：写配置、热加载；写不成（非法组合、空文本）也要把控件同步回真实值。
    pub fn change_setting(&mut self, setting: Setting, value: SettingValue) {
        // 密钥值不进日志
        tracing::info!(?setting, "设置");
        let config = self.settings.config().clone();
        match (setting, value) {
            (Setting::NewPhrase, _) => {
                self.preferences.edit_phrase(&config, None);
                return;
            }
            (Setting::EditPhrase, _) => {
                if let Some(index) = self.preferences.selected_phrase() {
                    self.preferences.edit_phrase(&config, Some(index));
                }
                return;
            }
            (Setting::CancelPhraseEdit, _) => {
                self.preferences.close_phrase_editor();
                return;
            }

            (Setting::PhraseDraft, _) => return,
            (Setting::SelectPhrase, SettingValue::Index(index)) => {
                self.preferences.select_phrase(&config, index);
                return;
            }
            (Setting::SavePhrase | Setting::DeletePhrase, _) => {
                if !self.phrases_are_current() {
                    return;
                }
                let config = self.settings.config();
                let mut phrases = config.custom_phrases.clone();
                let mut saved_index = phrases.len();
                if setting == Setting::DeletePhrase {
                    let Some(index) = self.preferences.selected_phrase() else {
                        return;
                    };
                    if index >= phrases.len() {
                        return;
                    }
                    phrases.remove(index);
                } else {
                    let (index, draft) = match self.preferences.phrase_draft(config) {
                        Ok(value) => value,
                        Err(error) => {
                            self.preferences.set_phrase_error(&error);
                            self.preferences.set_status(&error);
                            return;
                        }
                    };
                    if let Some(index) = index {
                        let Some(phrase) = phrases.get_mut(index) else {
                            return;
                        };
                        *phrase = draft;
                        saved_index = index;
                    } else {
                        phrases.push(draft);
                    }
                }
                let Some(path) = self.settings.path() else {
                    return;
                };
                if let Err(error) = glimmer_platform::Config::set_custom_phrases(path, &phrases) {
                    self.preferences.set_phrase_error(&error);
                    self.preferences.set_status(&error);
                    return;
                }
                self.preferences.close_phrase_editor();
                self.settings.reload();
                self.apply_config(false);
                if setting == Setting::SavePhrase {
                    self.preferences
                        .select_phrase(self.settings.config(), saved_index + 1);
                }
                self.preferences.set_status("自定义短语已保存");
                return;
            }
            (Setting::FullWidthPunctuation, SettingValue::Index(index)) => {
                self.settings
                    .set_bool("general", "full_width_punctuation", index == 0);
            }
            (Setting::LearningLanguage, SettingValue::Index(index)) => {
                // 菜单最后一项是「不显示译文」
                let code = self
                    .languages
                    .get(index)
                    .map_or(LEARNING_LANGUAGE_OFF, |language| language.code());
                self.settings
                    .set_value("general", "learning_language", code);
            }
            (Setting::PageSize, SettingValue::Index(index)) => {
                self.settings
                    .set_value("general", "page_size", index as i64 + 1);
            }
            (Setting::PageKeys, SettingValue::Index(index)) => {
                if let Some(pair) = PAGE_KEY_OPTIONS.get(index) {
                    self.settings.set_value("general", "page_keys", *pair);
                }
            }
            (Setting::Theme, SettingValue::Index(index)) => {
                if let Some(theme) = ThemeMode::ALL.get(index) {
                    self.settings.set_value("general", "theme", theme.key());
                }
            }
            (Setting::ColorScheme, SettingValue::Index(index)) => {
                if let Some(scheme) = glimmer_platform::ColorScheme::ALL.get(index) {
                    self.settings
                        .set_value("general", "color_scheme", scheme.key());
                }
            }
            (Setting::BackgroundColor, SettingValue::Text(hex)) => {
                self.settings.set_value("general", "background_color", hex);
            }
            (Setting::HighlightColor, SettingValue::Text(hex)) => {
                self.settings.set_value("general", "highlight_color", hex);
            }
            (Setting::ResetColors, _) => {
                self.settings.set_value("general", "background_color", "");
                self.settings.set_value("general", "highlight_color", "");
            }
            (Setting::Renderer, SettingValue::Index(index)) => {
                if let Some(renderer) = CandidateRenderer::ALL.get(index) {
                    self.settings
                        .set_value("general", "renderer", renderer.key());
                }
            }
            (Setting::Font, SettingValue::Text(text)) => {
                let font = text.trim();
                let font = if font == DEFAULT_FONT_LABEL { "" } else { font };
                self.settings.set_value("general", "font", font);
            }
            (Setting::Layout, SettingValue::Index(index)) => {
                if let Some(layout) = LayoutMode::ALL.get(index) {
                    self.settings.set_value("general", "layout", layout.key());
                }
            }
            (Setting::PunctuationMode, SettingValue::Index(index)) => {
                if let Some(mode) = glimmer_core::PunctuationMode::ALL.get(index) {
                    self.settings
                        .set_value("general", "punctuation_mode", mode.key());
                }
            }
            // 菜单项从最小字号起一档一点，越界的下标夹回范围内
            (Setting::FontSize, SettingValue::Index(index)) => {
                let size = (glimmer_platform::MIN_FONT_SIZE as usize + index)
                    .min(glimmer_platform::MAX_FONT_SIZE as usize);
                self.settings.set_value("general", "font_size", size as i64);
            }
            (Setting::Preedit, SettingValue::Index(index)) => {
                if let Some(mode) = PreeditMode::ALL.get(index) {
                    self.settings.set_value("general", "preedit", mode.key());
                }
            }
            (Setting::QuestionMark, SettingValue::Bool(on)) => {
                self.settings.set_bool("shortcut", "question_mark", on);
            }
            (Setting::ExpressionKey | Setting::QuestionKey, SettingValue::Index(index)) => {
                if let Some(&key) = ModeKeys::CANDIDATES.get(index) {
                    let mut keys = config.shortcut.mode.sanitized();
                    let name = if setting == Setting::ExpressionKey {
                        keys.expression = key;
                        "expression"
                    } else {
                        keys.question = key;
                        "question"
                    };
                    if keys.is_valid() {
                        self.settings.set_value("shortcut", name, key.to_string());
                    } else {
                        tracing::warn!("表达式键与问字键不能相同，未改");
                    }
                }
            }
            (
                Setting::TranslationKeys | Setting::TranslationSecondKeys,
                SettingValue::Text(text),
            ) => match text.parse::<Modifiers>() {
                Ok(chosen) => {
                    let (first, second) = config.shortcut.translation_keys();
                    let (name, other) = if setting == Setting::TranslationKeys {
                        ("translation", second)
                    } else {
                        ("translation_second", first)
                    };
                    if chosen == other {
                        tracing::warn!("两组译词快捷键不能相同，未改");
                    } else {
                        self.settings.set_value("shortcut", name, chosen.key());
                    }
                }
                Err(error) => tracing::warn!(%error, "修饰键组合不合法，未改"),
            },
            (Setting::DeleteCandidateKeys, SettingValue::Text(text)) => {
                match text.parse::<Modifiers>() {
                    Ok(chosen) => {
                        let (first, second) = config.shortcut.translation_keys();
                        if chosen == first || chosen == second {
                            tracing::warn!("删候选的快捷键不能与译词快捷键相同，未改");
                        } else {
                            self.settings
                                .set_value("shortcut", "delete_candidate", chosen.key());
                        }
                    }
                    Err(error) => tracing::warn!(%error, "修饰键组合不合法，未改"),
                }
            }
            (Setting::ModeSwitchKeys, SettingValue::Text(text)) => {
                match text.parse::<ModeSwitch>() {
                    Ok(chosen) => {
                        let candidate = ShortcutConfig {
                            mode_switch: chosen,
                            ..config.shortcut
                        };
                        if candidate.mode_switch_keys().is_some() {
                            self.settings
                                .set_value("shortcut", "mode_switch", chosen.key_string());
                        } else {
                            tracing::warn!(
                                "切换键须为单击 Shift 或修饰键加字母，且不能与翻译键相同，未改"
                            );
                        }
                    }
                    Err(error) => tracing::warn!(%error, "切换键不合法，未改"),
                }
            }
            (Setting::TranslateSelectionKeys, SettingValue::Text(text)) => {
                match text.parse::<KeyCombo>() {
                    Ok(combo) if config.shortcut.mode_switch.combo() != Some(combo) => {
                        self.settings.set_value(
                            "shortcut",
                            "translate_selection",
                            combo.key_string(),
                        );
                    }
                    Ok(_) => tracing::warn!("翻译键不能与中英文切换键相同，未改"),
                    Err(error) => tracing::warn!(%error, "快捷键不合法，未改"),
                }
            }
            // 与中英切换、翻译键相同或不是修饰键 + 字母时不写，免得一个组合键触发两个动作
            (Setting::EnglishAssistKeys, SettingValue::Text(text)) => {
                match text.parse::<KeyCombo>() {
                    Ok(combo) => {
                        let candidate = ShortcutConfig {
                            english_assist: combo,
                            ..config.shortcut
                        };
                        if candidate.english_assist_keys().is_some() {
                            self.settings.set_value(
                                "shortcut",
                                "english_assist",
                                combo.key_string(),
                            );
                        } else {
                            tracing::warn!(
                                "开关英文辅助须为修饰键加字母，且不能与中英切换、翻译键相同，未改"
                            );
                        }
                    }
                    Err(error) => tracing::warn!(%error, "快捷键不合法，未改"),
                }
            }
            (Setting::SpeechEnabled, SettingValue::Bool(on)) => {
                self.settings.set_bool("speech", "enabled", on);
            }
            (
                setting @ (Setting::SpeechKeys | Setting::SpeechHoldKeys),
                SettingValue::Text(text),
            ) => {
                if let Ok(chosen) = text.parse::<glimmer_platform::SpeechKey>() {
                    let mut candidate = config.shortcut;
                    let key = if setting == Setting::SpeechKeys {
                        candidate.speech = chosen;
                        "speech"
                    } else {
                        candidate.speech_hold = chosen;
                        "speech_hold"
                    };
                    let valid = if setting == Setting::SpeechKeys {
                        candidate.speech_keys()
                    } else {
                        candidate
                            .speech_hold_keys()
                            .filter(|key| *key != candidate.speech)
                    };
                    if chosen == glimmer_platform::SpeechKey::Disabled || valid.is_some() {
                        self.settings
                            .set_value("shortcut", key, chosen.key_string());
                    } else {
                        self.apply_config(false);
                        self.preferences
                            .set_status("语音快捷键与其他动作冲突，请重新录制。");
                        return;
                    }
                }
            }
            (Setting::ResetShortcuts, _) => {
                let defaults = ShortcutConfig::default();
                self.settings
                    .set_value("shortcut", "speech", defaults.speech.key_string());
                self.settings.set_value(
                    "shortcut",
                    "speech_hold",
                    defaults.speech_hold.key_string(),
                );
                self.settings.set_value(
                    "shortcut",
                    "mode_switch",
                    defaults.mode_switch.key_string(),
                );
                self.settings
                    .set_value("general", "page_keys", PAGE_KEY_OPTIONS[0]);
                self.settings.set_value(
                    "shortcut",
                    "expression",
                    defaults.mode.expression.to_string(),
                );
                self.settings
                    .set_value("shortcut", "question", defaults.mode.question.to_string());
                self.settings
                    .set_bool("shortcut", "question_mark", defaults.mode.question_mark);
                self.settings
                    .set_value("shortcut", "translation", defaults.translation.key());
                self.settings.set_value(
                    "shortcut",
                    "translation_second",
                    defaults.translation_second.key(),
                );
                self.settings.set_value(
                    "shortcut",
                    "translate_selection",
                    defaults.translate_selection.key_string(),
                );
                self.settings.set_value(
                    "shortcut",
                    "english_assist",
                    defaults.english_assist.key_string(),
                );
                self.settings.set_value(
                    "shortcut",
                    "delete_candidate",
                    defaults.delete_candidate.key(),
                );
            }
            (Setting::DictionaryEnabled(index), SettingValue::Bool(on)) => {
                if let Some(info) = self.dictionary_list.get(index).cloned() {
                    if info.builtin {
                        self.set_domain_enabled(&info.stem, on);
                    } else {
                        self.set_dictionary_enabled(&info.stem, on);
                    }
                }
            }
            (Setting::DictionaryRemove(index), _) => {
                self.remove_dictionary(index);
                return;
            }
            (Setting::ImportDictionary, _) => {
                if let Some(path) = crate::preferences::choose_dictionary_file() {
                    self.import_dictionary(&path);
                }
                return;
            }
            (Setting::Fuzzy(index), SettingValue::Bool(on)) => {
                self.settings
                    .set_bool("fuzzy", FuzzyRules::NAMES[index], on);
            }
            (Setting::CloudEnabled, SettingValue::Bool(on)) => {
                self.settings.set_bool("predict", "enabled", on);
            }
            (Setting::LocalModelEnabled, SettingValue::Bool(on)) => {
                self.settings.set_bool("model", "enabled", on);
            }
            (Setting::CloudSlots, SettingValue::Index(index)) => {
                self.settings.set_value("predict", "slots", index as i64);
            }
            (Setting::Traditional, SettingValue::Bool(on)) => {
                self.settings.set_bool("general", "traditional", on);
            }
            (Setting::EnglishCandidates, SettingValue::Bool(on)) => {
                self.settings.set_bool("general", "english_candidates", on);
            }
            (Setting::EnglishPrediction, SettingValue::Bool(on)) => {
                self.settings.set_bool("general", "english_prediction", on);
            }
            (Setting::ChineseFirst, SettingValue::Bool(on)) => {
                self.settings.set_bool("general", "chinese_first", on);
            }
            (Setting::MixedEnglishCandidates, SettingValue::Bool(on)) => {
                self.settings
                    .set_bool("general", "mixed_english_candidates", on);
            }
            (Setting::EmojiCandidates, SettingValue::Bool(on)) => {
                self.settings.set_bool("general", "emoji_candidates", on);
            }
            (Setting::TranslationReading, SettingValue::Bool(on)) => {
                self.settings.set_bool("general", "translation_reading", on);
            }
            // 勾上写缺省的终端 / 编辑器列表，去掉写空表；手改过的列表勾一下就回缺省
            (Setting::EnglishCandidatesOffInApps, SettingValue::Bool(on)) => {
                let apps: toml_edit::Array = if on {
                    DEFAULT_ENGLISH_CANDIDATES_OFF.iter().copied().collect()
                } else {
                    toml_edit::Array::new()
                };
                self.settings
                    .set_value("apps", "english_candidates_off", apps);
            }
            // 弹出菜单按 Scheme::ALL 的顺序，写的是 [general] scheme。
            // 顺手把旧键清干净：scheme 为空时 Core 才去看 shuangpin / zhuyin，留着它们会让手改过配置的人
            // 看到两套值并存，日后再清空 scheme 就跳回旧方案
            (Setting::Scheme, SettingValue::Index(index)) => {
                let scheme = Scheme::ALL.get(index).copied().unwrap_or(Scheme::Pinyin);
                self.settings.set_value("general", "scheme", scheme.key());
                self.settings.set_value("general", "shuangpin", "");
                self.settings.set_bool("general", "zhuyin", false);
            }
            // 弹出菜单第 0 项是「关」，之后按 WUBI_VARIANTS 的顺序
            (Setting::Wubi, SettingValue::Index(index)) => {
                let key = index
                    .checked_sub(1)
                    .and_then(|i| WUBI_VARIANTS.get(i))
                    .map_or("", |variant| variant.config_key());
                self.settings.set_value("general", "wubi", key);
            }
            (Setting::WubiAutoSelect, SettingValue::Bool(on)) => {
                self.settings.set_bool("wubi", "auto_select", on);
            }
            (Setting::WubiSentence, SettingValue::Bool(on)) => {
                self.settings.set_bool("wubi", "sentence", on);
            }
            (Setting::WubiHint, SettingValue::Bool(on)) => {
                self.settings.set_bool("wubi", "hint", on);
            }
            // 文本框失焦也会发 action：值没变就不写，免得每次切窗口都重写一遍配置
            (Setting::BaseUrl, SettingValue::Text(text)) => {
                let text = text.trim();
                if !text.is_empty() && text != config.predict.base_url {
                    self.settings.set_value("predict", "base_url", text);
                }
            }
            (Setting::Model, SettingValue::Text(text)) => {
                let text = text.trim();
                if !text.is_empty() && text != config.predict.model {
                    self.settings.set_value("predict", "model", text);
                }
            }
            (Setting::ApiKey, SettingValue::Text(text)) => {
                let text = text.trim();
                if !text.is_empty() && self.settings.set_env_var(&config.predict.api_key_env, text)
                {
                    // 密钥换了必须重建 Predictor
                    self.apply_config(true);
                    return;
                }
            }
            (Setting::TestCloud, _) => {
                self.start_cloud_test();
                return;
            }
            (Setting::OpenConfigFile, _) => {
                if let Some(path) = self.settings.path() {
                    open_with_system(&["-t", &path.to_string_lossy()]);
                }
                return;
            }
            (Setting::InputLog, SettingValue::Bool(on)) => {
                self.settings.set_bool("general", "input_log", on);
            }
            (Setting::Learning, SettingValue::Bool(on)) => {
                self.settings.set_bool("general", "learning", on);
            }
            (Setting::SystemTextReplacements, SettingValue::Bool(on)) => {
                self.settings
                    .set_bool("general", "system_text_replacements", on);
            }
            (Setting::LearnText, _) => {
                let sources = crate::preferences::choose_text_sources();
                if !sources.is_empty() {
                    self.learn_from_text(&sources);
                }
                return;
            }
            (Setting::ClearInputLog, _) => {
                self.clear_input_log();
                return;
            }
            (Setting::VerboseLog, SettingValue::Bool(on)) => {
                let level = if on { LogLevel::Debug } else { LogLevel::Info };
                self.settings.set_value("general", "log_level", level.key());
            }
            (Setting::OpenWebsite, _) => {
                open_with_system(&[crate::preferences::WEBSITE_URL]);
                return;
            }
            (Setting::UpdateCheck, SettingValue::Bool(on)) => {
                self.settings.set_bool("update", "check", on);
            }
            (Setting::CheckUpdate, _) => {
                self.start_update_check(true);
                return;
            }
            (Setting::InstallUpdate, _) => {
                self.start_update_download();
                return;
            }
            (Setting::OpenRepository, _) => {
                open_with_system(&[crate::preferences::REPOSITORY_URL]);
                return;
            }
            (Setting::OpenLogDirectory, _) => {
                if let Some(dir) = logging::log_dir() {
                    open_with_system(&[&dir.to_string_lossy()]);
                }
                return;
            }
            (Setting::CopyDiagnostics, _) => {
                copy_to_pasteboard(&self.diagnostics());
                self.preferences
                    .set_status("诊断信息已复制到剪贴板，粘贴给作者即可");
                return;
            }
            (Setting::ExportLogs, _) => {
                match logging::export_logs() {
                    Ok(zip) => {
                        open_with_system(&["-R", &zip.to_string_lossy()]);
                        self.preferences
                            .set_status("日志已打包到桌面，发给作者即可");
                    }
                    Err(error) => self
                        .preferences
                        .set_status(&format!("打包日志失败：{error}")),
                }
                return;
            }
            (setting, value) => tracing::warn!(?setting, ?value, "设置项与控件值不匹配"),
        }
        self.apply_config(false);
    }
}
