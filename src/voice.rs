use tts::Tts;

#[derive(Default)]
pub struct Voice {
    engine: Option<Tts>,
    last_error: Option<String>,
}

impl Voice {
    pub fn new() -> Self {
        match Tts::default() {
            Ok(engine) => Self {
                engine: Some(engine),
                last_error: None,
            },
            Err(error) => Self {
                engine: None,
                last_error: Some(format!("系统语音不可用：{error}")),
            },
        }
    }

    pub fn speak(&mut self, text: &str) {
        let Some(engine) = self.engine.as_mut() else {
            return;
        };

        let _ = engine.stop();
        if let Err(error) = engine.speak(text, true) {
            self.last_error = Some(format!("朗读失败：{error}"));
        } else {
            self.last_error = None;
        }
    }

    pub fn stop(&mut self) {
        if let Some(engine) = self.engine.as_mut() {
            let _ = engine.stop();
        }
    }

    pub fn warning(&self) -> Option<&str> {
        self.last_error.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unavailable_voice_keeps_warning_and_does_not_panic() {
        let mut voice = Voice {
            engine: None,
            last_error: Some("系统语音不可用".to_owned()),
        };
        voice.speak("爸爸");
        voice.stop();
        assert_eq!(voice.warning(), Some("系统语音不可用"));
    }
}
