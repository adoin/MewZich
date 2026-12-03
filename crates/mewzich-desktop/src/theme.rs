use gpui::{prelude::*, *};
use serde::{Deserialize, Serialize};

/// User theme. `hue`/`saturation`/`lightness` describe the accent as picked in
/// light mode; every other accent state is derived from it by S/L offsets.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Theme {
    pub hue: f32,
    pub saturation: f32,
    pub lightness: f32,
    /// Manual brightness; ignored while `follow_backdrop` is on.
    pub dark: bool,
    /// Pick light/dark from the luminance of whatever is behind the window.
    pub follow_backdrop: bool,
}
impl Default for Theme {
    fn default() -> Self {
        Self {
            hue: 164.,
            saturation: 0.53,
            lightness: 0.29,
            dark: false,
            follow_backdrop: false,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub hue: f32,
    pub saturation: f32,
    pub lightness: f32,
    pub dark: f32,
}
impl Theme {
    pub fn with_accent(self, accent: Hsla) -> Self {
        Self {
            hue: accent.h * 360.,
            saturation: accent.s,
            lightness: accent.l,
            ..self
        }
    }
    pub fn blend(self, next: Self, amount: f32) -> Palette {
        let shift = (next.hue - self.hue + 540.).rem_euclid(360.) - 180.;
        let mix = |a: f32, b: f32| a + (b - a) * amount;
        Palette {
            hue: (self.hue + shift * amount).rem_euclid(360.),
            saturation: mix(self.saturation, next.saturation),
            lightness: mix(self.lightness, next.lightness),
            dark: mix(
                f32::from(u8::from(self.dark)),
                f32::from(u8::from(next.dark)),
            ),
        }
    }
}

/// Parses `#RRGGBB` / `RRGGBB` into an accent colour.
pub fn parse_hex(text: &str) -> Option<Hsla> {
    let hex = text.trim().trim_start_matches('#');
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(hex, 16).ok()?;
    Some(rgb(value).into())
}

pub fn to_hex(color: Hsla) -> String {
    let rgba = color.to_rgb();
    let channel = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    format!(
        "#{:02X}{:02X}{:02X}",
        channel(rgba.r),
        channel(rgba.g),
        channel(rgba.b)
    )
}

impl Palette {
    /// Neutral tinted with the accent hue. Chroma follows the accent's own
    /// saturation, so a grey accent yields truly grey neutrals.
    pub fn hsl(self, saturation: f32, lightness: f32) -> Hsla {
        let chroma = (self.saturation / 0.53).clamp(0., 1.);
        hsla(self.hue / 360., saturation * chroma, lightness, 1.)
    }
    fn light(self, day: f32, night: f32) -> f32 {
        day + (night - day) * self.dark
    }
    /// Accent lightness for the current brightness. Dark mode lifts dark
    /// accents so they stay visible: L' = max(L, 1 - 1.2 L).
    fn accent_l(self) -> f32 {
        let night = self
            .lightness
            .max(1. - 1.2 * self.lightness)
            .clamp(0.45, 0.85);
        self.light(self.lightness, night)
    }
    /// Direction that increases contrast against the accent itself.
    fn accent_step(self) -> f32 {
        if self.accent_l() < 0.5 { 1. } else { -1. }
    }
    fn accent_with(self, saturation: f32, lightness: f32) -> Hsla {
        hsla(
            self.hue / 360.,
            saturation.clamp(0., 1.),
            lightness.clamp(0., 1.),
            1.,
        )
    }
    pub fn text(self) -> Hsla {
        self.hsl(0.20, self.light(0.16, 0.91))
    }
    pub fn muted(self) -> Hsla {
        self.hsl(0.10, self.light(0.40, 0.64))
    }
    pub fn accent(self) -> Hsla {
        self.accent_with(self.saturation, self.accent_l())
    }
    /// Hover: same hue, L nudged 6% away from the accent, slight S lift.
    pub fn accent_hover(self) -> Hsla {
        self.accent_with(
            self.saturation * 1.04,
            self.accent_l() + 0.06 * self.accent_step(),
        )
    }
    /// Pressed: deeper L shift, slightly desaturated.
    pub fn accent_pressed(self) -> Hsla {
        self.accent_with(
            self.saturation * 0.94,
            self.accent_l() + 0.12 * self.accent_step(),
        )
    }
    /// Soft selection fill.
    pub fn accent_tint(self) -> Hsla {
        self.accent().opacity(self.light(0.14, 0.20))
    }
    /// Foreground on accent fills: near-white on dark accents, near-black on light.
    pub fn on_accent(self) -> Hsla {
        if self.accent_l() < 0.6 {
            self.accent_with(self.saturation * 0.15, 0.98)
        } else {
            self.accent_with(self.saturation * 0.35, 0.11)
        }
    }
    pub fn hover(self) -> Hsla {
        self.hsl(0.15, self.light(0.89, 0.18))
    }
    pub fn danger(self) -> Hsla {
        hsla(8. / 360., 0.55, self.light(0.42, 0.69), 1.)
    }
    /// Veil over the DWM blur: keeps text legible while the desktop shows through.
    pub fn veil(self) -> Hsla {
        self.hsl(0.12, self.light(0.96, 0.09))
            .opacity(self.light(0.50, 0.40))
    }
    /// Frosted pane film.
    pub fn surface(self) -> Hsla {
        self.hsl(0.10, self.light(0.99, 0.16))
    }
    pub fn pane(self) -> Hsla {
        self.surface().opacity(self.light(0.74, 0.40))
    }
    /// Translucent inset well.
    pub fn well(self) -> Hsla {
        self.hsl(0.12, self.light(0.97, 0.05))
            .opacity(self.light(0.30, 0.22))
    }
    pub fn control(self) -> Hsla {
        self.surface().opacity(self.light(0.42, 0.20))
    }
    pub fn overlay(self) -> Hsla {
        hsla(self.hue / 360., 0.18, 0.05, self.light(0.30, 0.45))
    }
    /// Near-opaque film for modal dialogs, so content behind never bleeds through.
    pub fn dialog(self) -> Hsla {
        self.hsl(0.10, self.light(0.97, 0.15)).opacity(0.96)
    }
    /// Specular hairline along glass edges.
    pub fn rim(self) -> Hsla {
        hsla(0., 0., 1., self.light(0.38, 0.08))
    }
}

/// Frosted pane: translucent film over the blurred desktop plus a light rim.
pub fn glass_surface(palette: Palette, radius: f32) -> Div {
    div()
        .relative()
        .rounded(px(radius))
        .bg(palette.pane())
        .border_1()
        .border_color(palette.rim())
}

/// Sidebar entry: no fill at rest, soft accent tint when selected.
pub fn nav_item(
    id: impl Into<ElementId>,
    glyph: &str,
    label: impl Into<SharedString>,
    palette: Palette,
    active: bool,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_3()
        .child(icon(
            glyph,
            16.,
            if active {
                palette.accent()
            } else {
                palette.muted()
            },
        ))
        .px_3()
        .py(px(9.))
        .rounded(px(10.))
        .cursor_pointer()
        .when(active, |item| {
            item.bg(palette.accent_tint())
                .text_color(palette.accent())
                .font_weight(FontWeight::SEMIBOLD)
        })
        .when(!active, |item| item.text_color(palette.text()))
        .hover(move |style| {
            if active {
                style
            } else {
                style.bg(palette.hover().opacity(0.45))
            }
        })
        .child(label)
}

/// Modal surface: opaque enough that the page behind cannot read through.
pub fn dialog_surface(palette: Palette) -> Div {
    div()
        .relative()
        .rounded(px(18.))
        .bg(palette.dialog())
        .border_1()
        .border_color(palette.rim())
        .shadow(vec![BoxShadow {
            color: hsla(0., 0., 0., 0.28),
            offset: point(px(0.), px(16.)),
            blur_radius: px(40.),
            spread_radius: px(-8.),
            inset: false,
        }])
}

/// Lucide icon from the embedded `gpui_icons` collection. Text glyphs such as
/// ♡ or ⏻ are missing from the UI fonts and render as tofu, so use these.
pub fn icon(name: &str, size: f32, color: Hsla) -> Svg {
    svg()
        .path(SharedString::from(format!("icons/lucide/{name}.svg")))
        .size(px(size))
        .flex_none()
        .text_color(color)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    /// Transparent at rest, text-coloured glyph.
    Ghost,
    /// Transparent at rest, accent glyph (e.g. a set favourite).
    Accent,
    /// Filled accent disc.
    Primary,
}

pub fn icon_button(
    id: impl Into<ElementId>,
    name: &str,
    palette: Palette,
    size: f32,
    tone: Tone,
) -> Stateful<Div> {
    let color = match tone {
        Tone::Ghost => palette.text(),
        Tone::Accent => palette.accent(),
        Tone::Primary => palette.on_accent(),
    };
    div()
        .id(id)
        .size(px(size))
        .flex_shrink_0()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .when(tone == Tone::Primary, |d| d.bg(palette.accent()))
        .hover(move |style| {
            style.bg(if tone == Tone::Primary {
                palette.accent_hover()
            } else {
                palette.hover().opacity(0.55)
            })
        })
        .active(move |style| {
            style.bg(if tone == Tone::Primary {
                palette.accent_pressed()
            } else {
                palette.hover().opacity(0.85)
            })
        })
        .child(icon(name, (size * 0.46).round(), color))
}

pub fn raised(palette: Palette) -> Div {
    glass_surface(palette, 16.)
}

pub fn recessed(palette: Palette) -> Div {
    div().relative().rounded(px(14.)).bg(palette.well())
}

pub fn icon_label_button(
    id: impl Into<ElementId>,
    glyph: &str,
    label: impl Into<SharedString>,
    palette: Palette,
    active: bool,
) -> Stateful<Div> {
    let color = if active {
        palette.on_accent()
    } else {
        palette.text()
    };
    button_base(id, palette, active)
        .child(icon(glyph, 16., color))
        .child(label.into())
}

pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    palette: Palette,
    active: bool,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    button_base(id, palette, active).child(label)
}

fn button_base(id: impl Into<ElementId>, palette: Palette, active: bool) -> Stateful<Div> {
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
            palette.control()
        })
        .text_color(if active {
            palette.on_accent()
        } else {
            palette.text()
        })
        .hover(move |style| {
            style.bg(if active {
                palette.accent_hover()
            } else {
                palette.hover().opacity(0.62)
            })
        })
        .active(move |style| {
            style.bg(if active {
                palette.accent_pressed()
            } else {
                palette.hover().opacity(0.9)
            })
        })
}

pub fn ease(value: f32) -> f32 {
    let t = value.clamp(0., 1.);
    1. - (1. - t).powi(3)
}
