use super::*;

impl Plugin {
    pub fn preview(&self) -> String {
        self.content.replace("\\n", "\n")
    }
    pub fn expand(&self) -> String {
        let now = chrono::Local::now();
        self.preview()
            .replace("{{date}}", &now.format("%Y-%m-%d").to_string())
            .replace("{{time}}", &now.format("%H:%M").to_string())
    }
}
