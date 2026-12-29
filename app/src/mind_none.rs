//! Built without the model: `goal` says so, all else works.
pub struct Question {
    pub ask: String,
    pub options: Option<Vec<String>>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub pick: usize,
    pub sure: f32,
}
pub struct Mind {
    pub on: Option<String>,
    pub odds: Vec<Vec<f32>>,
}
impl Mind {
    pub fn load(_: &std::path::Path, _: impl Fn(&str) -> bool) -> Result<Mind, String> {
        Err("this build of Basira has no model".into())
    }
    pub fn probe(_: &std::path::Path) -> bool {
        false
    }
    pub fn decide(&mut self, _: &str, _: &[Question]) -> Result<Vec<Answer>, String> {
        Err("this build of Basira has no model".into())
    }

    pub fn sees(&self) -> bool {
        false
    }

    pub fn see(&mut self, _: &image::RgbImage, state: &str, qs: &[Question]) -> Result<Vec<Answer>, String> {
        self.decide(state, qs)
    }
}
