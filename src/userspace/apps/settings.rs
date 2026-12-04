use crate::kernel::framebuffer::Color;

pub struct SettingsApp {
    accent_index: u8,
    high_contrast: bool,
}

impl SettingsApp {
    pub const fn new() -> Self {
        Self { accent_index: 0, high_contrast: false }
    }

    pub fn accent(&self) -> Color {
        match self.accent_index {
            1 => Color::rgb(247, 177, 82),
            2 => Color::rgb(102, 181, 232),
            _ => Color::rgb(105, 218, 185),
        }
    }

    pub fn high_contrast(&self) -> bool {
        self.high_contrast
    }

    pub fn handle_click(&mut self, window_x: u32, window_y: u32, x: u32, y: u32) -> bool {
        let local_x = x.saturating_sub(window_x);
        let local_y = y.saturating_sub(window_y);

        if (132..164).contains(&local_y) {
            for (index, swatch_x) in [28u32, 70, 112].iter().enumerate() {
                if (*swatch_x..*swatch_x + 30).contains(&local_x)
                    && self.accent_index != index as u8
                {
                    self.accent_index = index as u8;
                    return true;
                }
            }
        }

        if (192..224).contains(&local_y) && (28..76).contains(&local_x) {
            self.high_contrast = !self.high_contrast;
            return true;
        }

        false
    }
}