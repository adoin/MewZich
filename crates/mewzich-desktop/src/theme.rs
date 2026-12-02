use gpui::{prelude::*, *};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Theme {
    pub hue: f32,
    pub dark: bool,
}
impl Default for Theme {
    fn default() -> Self {
        Self {
            hue: 164.,
            dark: false,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub hue: f32,
    pub dark: f32,
}
impl Theme {
    pub fn blend(self, next: Self, amount: f32) -> Palette {
        let shift = (next.hue - self.hue + 540.).rem_euclid(360.) - 180.;
        Palette {
            hue: (self.hue + shift * amount).rem_euclid(360.),
            dark: f32::from(u8::from(self.dark))
                + (f32::from(u8::from(next.dark)) - f32::from(u8::from(self.dark))) * amount,
        }
    }
}
impl Palette {
    pub fn hsl(self, saturation: f32, lightness: f32) -> Hsla {
        hsla(self.hue / 360., saturation, lightness, 1.)
    }
    fn light(self, day: f32, night: f32) -> f32 {
        day + (night - day) * self.dark
    }
    pub fn background(self) -> Hsla {
        self.hsl(0.12, self.light(0.93, 0.105))
    }
    pub fn surface(self) -> Hsla {
        self.hsl(0.10, self.light(0.965, 0.135))
    }
    pub fn well(self) -> Hsla {
        self.hsl(0.12, self.light(0.89, 0.09))
    }
    pub fn text(self) -> Hsla {
        self.hsl(0.20, self.light(0.16, 0.91))
    }
    pub fn muted(self) -> Hsla {
        self.hsl(0.10, self.light(0.40, 0.64))
    }
    pub fn accent(self) -> Hsla {
        self.hsl(0.53, self.light(0.29, 0.65))
    }
    pub fn on_accent(self) -> Hsla {
        self.hsl(0.12, self.light(0.97, 0.10))
    }
    pub fn accent_soft(self) -> Hsla {
        self.hsl(0.24, self.light(0.85, 0.21))
    }
    pub fn hover(self) -> Hsla {
        self.hsl(0.15, self.light(0.89, 0.18))
    }
    pub fn danger(self) -> Hsla {
        hsla(8. / 360., 0.55, self.light(0.42, 0.69), 1.)
    }
    pub fn overlay(self) -> Hsla {
        hsla(self.hue / 360., 0.16, 0.04, 0.32)
    }
    pub fn shade(self) -> Hsla {
        hsla(
            self.hue / 360.,
            0.12,
            self.light(0.34, 0.02),
            self.light(0.10, 0.28),
        )
    }
    pub fn highlight(self) -> Hsla {
        hsla(
            self.hue / 360.,
            0.08,
            self.light(0.99, 0.24),
            self.light(0.34, 0.14),
        )
    }
    pub fn raised(self) -> Vec<BoxShadow> {
        vec![
            shadow(self.shade(), 3., 4., 10.),
            shadow(self.highlight(), -2., -2., 8.),
        ]
    }
    pub fn small_shadow(self) -> Vec<BoxShadow> {
        vec![
            shadow(self.shade(), 2., 2., 6.),
            shadow(self.highlight(), -1., -1., 5.),
        ]
    }
}
fn shadow(color: Hsla, x: f32, y: f32, blur: f32) -> BoxShadow {
    BoxShadow {
        color,
        offset: point(px(x), px(y)),
        blur_radius: px(blur),
        spread_radius: px(0.),
    }
}

pub fn raised(palette: Palette) -> Div {
    div()
        .relative()
        .rounded(px(18.))
        .bg(palette.surface())
        .shadow(palette.raised())
}

pub fn recessed(palette: Palette) -> Div {
    div().relative().rounded(px(14.)).bg(palette.well())
}

pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    palette: Palette,
    active: bool,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .gap_2()
        .px_4()
        .py_2()
        .rounded(px(12.))
        .cursor_pointer()
        .bg(if active {
            palette.accent()
        } else {
            palette.surface()
        })
        .text_color(if active {
            palette.on_accent()
        } else {
            palette.text()
        })
        .when(active, |d| d.shadow(palette.small_shadow()))
        .hover(move |style| {
            style.bg(if active {
                palette.hsl(0.55, palette.accent().l + 0.04)
            } else {
                palette.hover()
            })
        })
        .child(label)
}

pub fn ease(value: f32) -> f32 {
    let t = value.clamp(0., 1.);
    1. - (1. - t).powi(3)
}
