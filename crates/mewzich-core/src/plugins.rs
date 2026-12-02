//! MewZich Plugin API v1. Declarative, bounded, no arbitrary native code or JS.
use crate::dsp::Effect;
use serde::Deserialize;
use std::collections::BTreeSet;

pub const MAX_MANIFEST_BYTES: usize = 64 * 1024;
pub const MAX_PLUGINS: usize = 32;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Slot {
    Playback,
    Lyrics,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Widget {
    Title,
    Artist,
    Album,
    Status,
    Controls,
    Progress,
    Lyrics,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Panel {
    pub slot: Slot,
    pub widgets: Vec<Widget>,
    #[serde(default = "one")]
    pub font_scale: f32,
    #[serde(default = "yes")]
    pub translation: bool,
    #[serde(default = "five")]
    pub lyric_lines: usize,
}
fn one() -> f32 {
    1.
}
fn yes() -> bool {
    true
}
fn five() -> usize {
    5
}
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Dsp {
    Gain {
        db: f32,
    },
    Eq3 {
        low_db: f32,
        mid_db: f32,
        high_db: f32,
    },
    StereoWidth {
        amount: f32,
    },
    Limiter {
        ceiling_db: f32,
    },
}
impl Dsp {
    pub fn effect(&self) -> Effect {
        match *self {
            Self::Gain { db } => Effect::Gain { db },
            Self::Eq3 {
                low_db,
                mid_db,
                high_db,
            } => Effect::Eq3 {
                low_db,
                mid_db,
                high_db,
            },
            Self::StereoWidth { amount } => Effect::StereoWidth { amount },
            Self::Limiter { ceiling_db } => Effect::Limiter { ceiling_db },
        }
    }
    fn valid(&self) -> bool {
        let within = |n: f32, min: f32, max: f32| n.is_finite() && (min..=max).contains(&n);
        match *self {
            Self::Gain { db } => within(db, -24., 12.),
            Self::Eq3 {
                low_db,
                mid_db,
                high_db,
            } => [low_db, mid_db, high_db]
                .into_iter()
                .all(|n| within(n, -12., 12.)),
            Self::StereoWidth { amount } => within(amount, 0., 2.),
            Self::Limiter { ceiling_db } => within(ceiling_db, -12., 0.),
        }
    }
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub api_version: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    pub panel: Option<Panel>,
    #[serde(default)]
    pub dsp: Vec<Dsp>,
}
impl Manifest {
    pub fn parse(source: &str) -> Result<Self, String> {
        if source.len() > MAX_MANIFEST_BYTES {
            return Err("插件清单超过 64 KiB".into());
        }
        let manifest: Self = serde_json::from_str(source)
            .map_err(|_| "插件清单不是有效的 API v1 JSON".to_string())?;
        if manifest.api_version != 1 {
            return Err("插件 API 版本不受支持（需要 1）".into());
        }
        if !crate::identity::valid_id(&manifest.id) {
            return Err("插件 ID 必须为有效的反向域名身份".into());
        }
        if manifest.name.trim().is_empty()
            || manifest.name.chars().count() > 48
            || crate::identity::version_parts(&manifest.version).is_none()
            || manifest.description.chars().count() > 240
        {
            return Err("插件名称、版本或描述长度无效".into());
        }
        if manifest.panel.is_none() && manifest.dsp.is_empty() {
            return Err("插件没有声明面板或 DSP".into());
        }
        if let Some(panel) = &manifest.panel {
            if panel.widgets.is_empty()
                || panel.widgets.len() > 7
                || panel
                    .widgets
                    .iter()
                    .enumerate()
                    .any(|(i, w)| panel.widgets[..i].contains(w))
                || !panel.font_scale.is_finite()
                || !(0.8..=1.5).contains(&panel.font_scale)
                || !(1..=12).contains(&panel.lyric_lines)
            {
                return Err("插件面板布局超过限制".into());
            }
        }
        if manifest.dsp.len() > 8 || !manifest.dsp.iter().all(Dsp::valid) {
            return Err("DSP 参数超出范围或超过 8 级".into());
        }
        Ok(manifest)
    }
}
#[derive(Clone, Default)]
pub struct Registry {
    pub plugins: Vec<Manifest>,
    pub errors: Vec<String>,
}
impl Registry {
    pub fn add(&mut self, source: &str, label: &str) {
        if self.plugins.len() >= MAX_PLUGINS {
            self.errors.push("插件数量超过 32 个，已停止加载".into());
            return;
        }
        match Manifest::parse(source) {
            Ok(manifest) if self.plugins.iter().any(|p| p.id == manifest.id) => {
                self.errors.push(format!("{label}: 插件 ID 重复"))
            }
            Ok(manifest) => self.plugins.push(manifest),
            Err(error) => self.errors.push(format!("{label}: {error}")),
        }
    }
    pub fn panel(&self, enabled: &[String], slot: Slot) -> Option<&Manifest> {
        enabled.iter().rev().find_map(|id| {
            self.plugins
                .iter()
                .find(|p| &p.id == id && p.panel.as_ref().is_some_and(|panel| panel.slot == slot))
        })
    }
    pub fn effects(&self, enabled: &[String]) -> Vec<Effect> {
        let mut seen = BTreeSet::new();
        enabled
            .iter()
            .filter(|id| seen.insert((*id).clone()))
            .filter_map(|id| self.plugins.iter().find(|p| &p.id == id))
            .flat_map(|p| p.dsp.iter().map(Dsp::effect))
            .take(16)
            .collect()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    const GOOD: &str = r#"{"api_version":1,"id":"com.test.panel","name":"Test","version":"1.0.0","panel":{"slot":"lyrics","widgets":["lyrics"]}}"#;
    #[test]
    fn validates_schema_and_capability_limits() {
        assert!(Manifest::parse(GOOD).is_ok());
        assert!(Manifest::parse(&GOOD.replace("\"api_version\":1", "\"api_version\":2")).is_err());
        assert!(
            Manifest::parse(&GOOD.replace(
                "\"widgets\":[\"lyrics\"]",
                "\"widgets\":[\"lyrics\"],\"font_scale\":99"
            ))
            .is_err()
        );
    }
    #[test]
    fn duplicate_plugins_are_rejected() {
        let mut registry = Registry::default();
        registry.add(GOOD, "a");
        registry.add(GOOD, "b");
        assert_eq!(registry.plugins.len(), 1);
        assert_eq!(registry.errors.len(), 1);
    }
    #[test]
    fn arbitrary_code_and_unknown_fields_are_rejected() {
        assert!(
            Manifest::parse(
                &GOOD.replace("\"version\":\"1\"", "\"version\":\"1\",\"script\":\"evil\"")
            )
            .is_err()
        );
    }
}
