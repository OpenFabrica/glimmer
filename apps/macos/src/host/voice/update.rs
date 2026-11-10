//! 一次主线程转写更新；IPC 在释放 Host 借用后执行。

use objc2::rc::Retained;
use objc2::runtime::AnyObject;

pub struct VoiceUpdate {
    pub client: Retained<AnyObject>,

    pub text: String,

    pub finished: bool,
}

impl VoiceUpdate {
    pub fn apply(self) {
        let client = crate::imk::TextClient::new(&self.client);
        if self.finished {
            if self.text.is_empty() {
                client.set_marked_text("", 0);
            } else {
                client.insert_text(&self.text);
            }
        } else {
            client.set_marked_text(&self.text, self.text.chars().count());
        }
    }
}
