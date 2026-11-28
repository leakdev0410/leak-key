use tiny_skia::Color;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

impl Rgba {
    pub fn to_skia(self) -> Color {
        Color::from_rgba8(self.0, self.1, self.2, self.3)
    }

    /// Win32 COLORREF is `0x00BBGGRR`.
    pub const fn to_colorref(self) -> u32 {
        (self.0 as u32) | ((self.1 as u32) << 8) | ((self.2 as u32) << 16)
    }

    pub fn lerp(a: Rgba, b: Rgba, t: f32) -> Rgba {
        let t = t.clamp(0.0, 1.0);
        let mix = |x: u8, y: u8| -> u8 {
            ((x as f32) + ((y as f32) - (x as f32)) * t)
                .round()
                .clamp(0.0, 255.0) as u8
        };
        Rgba(mix(a.0, b.0), mix(a.1, b.1), mix(a.2, b.2), mix(a.3, b.3))
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub bg: Rgba,
    pub surface: Rgba,
    pub nav_bg: Rgba,
    pub text: Rgba,
    pub text_muted: Rgba,
    pub accent: Rgba,
    pub accent_hover: Rgba,
    pub link: Rgba,
    pub track_off: Rgba,
    pub seg_bg: Rgba,
    pub seg_thumb: Rgba,
    pub hairline: Rgba,
    pub shadow: Rgba,
    pub toast_bg: Rgba,
    pub toast_fg: Rgba,
    pub chip_hover_bg: Rgba,
    pub backdrop: Rgba,
}

impl Theme {
    pub const fn light() -> Self {
        Self {
            dark: false,
            bg: Rgba(0xF5, 0xF5, 0xF7, 0xFF),
            surface: Rgba(0xFF, 0xFF, 0xFF, 0xFF),
            nav_bg: Rgba(0xFF, 0xFF, 0xFF, 0xFF),
            text: Rgba(0x1D, 0x1D, 0x1F, 0xFF),
            text_muted: Rgba(0x6E, 0x6E, 0x73, 0xFF),
            accent: Rgba(0x00, 0x71, 0xE3, 0xFF),
            accent_hover: Rgba(0x00, 0x77, 0xED, 0xFF),
            link: Rgba(0x00, 0x66, 0xCC, 0xFF),
            track_off: Rgba(0xC7, 0xC7, 0xCC, 0xFF),
            seg_bg: Rgba(0xE9, 0xE9, 0xEE, 0xFF),
            seg_thumb: Rgba(0xFF, 0xFF, 0xFF, 0xFF),
            hairline: Rgba(0x00, 0x00, 0x00, 0x14),
            shadow: Rgba(0x00, 0x00, 0x00, 0x0B),
            toast_bg: Rgba(0x1D, 0x1D, 0x1F, 0xFF),
            toast_fg: Rgba(0xF5, 0xF5, 0xF7, 0xFF),
            chip_hover_bg: Rgba(0xEC, 0xF3, 0xFC, 0xFF),
            backdrop: Rgba(0x00, 0x00, 0x00, 0x6B),
        }
    }

    pub const fn dark() -> Self {
        Self {
            dark: true,
            bg: Rgba(0x00, 0x00, 0x00, 0xFF),
            surface: Rgba(0x1C, 0x1C, 0x1E, 0xFF),
            nav_bg: Rgba(0x16, 0x16, 0x17, 0xFF),
            text: Rgba(0xF5, 0xF5, 0xF7, 0xFF),
            text_muted: Rgba(0x86, 0x86, 0x8B, 0xFF),
            accent: Rgba(0x00, 0x71, 0xE3, 0xFF),
            accent_hover: Rgba(0x00, 0x77, 0xED, 0xFF),
            link: Rgba(0x29, 0x97, 0xFF, 0xFF),
            track_off: Rgba(0x3A, 0x3A, 0x3C, 0xFF),
            seg_bg: Rgba(0x2C, 0x2C, 0x2E, 0xFF),
            seg_thumb: Rgba(0x48, 0x48, 0x4A, 0xFF),
            hairline: Rgba(0xFF, 0xFF, 0xFF, 0x1F),
            shadow: Rgba(0x00, 0x00, 0x00, 0x00),
            toast_bg: Rgba(0xF5, 0xF5, 0xF7, 0xFF),
            toast_fg: Rgba(0x1D, 0x1D, 0x1F, 0xFF),
            chip_hover_bg: Rgba(0x1D, 0x2C, 0x3E, 0xFF),
            backdrop: Rgba(0x00, 0x00, 0x00, 0x8C),
        }
    }
}

/// Underdamped spring tuned to `--spring-snappy` (~1.5% overshoot, settles ~400ms).
#[derive(Debug, Clone, Copy)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
}

impl Spring {
    pub const fn new(initial: f32) -> Self {
        Self {
            value: initial,
            velocity: 0.0,
            target: initial,
        }
    }

    pub fn set_immediate(&mut self, val: f32) {
        self.value = val;
        self.target = val;
        self.velocity = 0.0;
    }

    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    pub fn is_settled(&self) -> bool {
        (self.value - self.target).abs() < 0.001 && self.velocity.abs() < 0.01
    }

    /// Advances the spring by `dt` seconds. Returns `true` if still animating.
    pub fn step(&mut self, dt: f32) -> bool {
        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }
        let dt = dt.clamp(0.001, 0.033);
        let omega = 24.0_f32;
        let zeta = 0.80_f32;
        let sub_dt = dt * 0.5;
        for _ in 0..2 {
            let accel =
                -omega * omega * (self.value - self.target) - 2.0 * zeta * omega * self.velocity;
            self.velocity += accel * sub_dt;
            self.value += self.velocity * sub_dt;
        }
        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
            false
        } else {
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_converges_to_target() {
        let mut s = Spring::new(0.0);
        s.set_target(1.0);
        for _ in 0..60 {
            s.step(0.016);
        }
        assert!(s.is_settled());
        assert!((s.value - 1.0).abs() < 0.001);
    }
}
