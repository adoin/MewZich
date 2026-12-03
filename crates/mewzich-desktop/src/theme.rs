use gpui::{prelude::*, *};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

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
    pub fn glass_edge(self) -> Hsla {
        hsla(
            self.hue / 360.,
            self.light(0.06, 0.08),
            self.light(0.99, 0.92),
            self.light(0.66, 0.30),
        )
    }
    pub fn raised(self) -> Vec<BoxShadow> {
        vec![shadow(
            self.shade().opacity(self.light(0.55, 0.78)),
            0.,
            8.,
            22.,
        )]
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
        inset: false,
    }
}

pub fn raised(palette: Palette) -> Div {
    glass_surface(palette, 18.)
}

pub fn recessed(palette: Palette) -> Div {
    div()
        .relative()
        .rounded(px(14.))
        .bg(palette.well().opacity(palette.light(0.36, 0.46)))
        .border_1()
        .border_color(palette.glass_edge().opacity(0.55))
}
pub fn glass_surface(palette: Palette, radius: f32) -> Div {
    static SHADER: OnceLock<BackdropShader> = OnceLock::new();
    let shader = SHADER
        .get_or_init(|| {
            BackdropShader::wgsl(include_str!("liquid_glass.wgsl")).with_gaussian_blur()
        })
        .clone();

    div()
        .relative()
        .rounded(px(radius))
        .bg(palette.surface().opacity(palette.light(0.08, 0.07)))
        .border_1()
        .border_color(palette.glass_edge().opacity(palette.light(0.27, 0.18)))
        .shadow(palette.raised())
        .on_paint_before_children(move |bounds, _, window, _| {
            let scale = window.raster_scale_factor();
            let tint = palette.surface().to_rgb();
            let accent = palette.accent().to_rgb();
            let uniforms = EffectUniforms::new()
                .with_slot(0, [radius * scale, 19. * scale, 26. * scale, palette.dark])
                .with_slot(1, [tint.r, tint.g, tint.b, palette.light(0.055, 0.08)])
                .with_slot(2, [accent.r, accent.g, accent.b, 0.12]);
            window.paint_backdrop_effect(
                PaintBackdropEffect::new(bounds, px(20.), shader.clone())
                    .uniforms(uniforms)
                    .corner_radii(Corners::all(px(radius)))
                    .opacity(0.70),
            );
        })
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
            palette.surface().opacity(palette.light(0.40, 0.46))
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
                palette.hover().opacity(0.72)
            })
        })
        .child(label)
}

pub fn ease(value: f32) -> f32 {
    let t = value.clamp(0., 1.);
    1. - (1. - t).powi(3)
}
