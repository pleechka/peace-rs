//! Interface texts. Peace's own translation files come later.
use peace_core::model::Filter;

#[derive(Clone, Copy, PartialEq)]
pub enum Lang { En, Ru }

impl Lang {
    /// From the `Language` setting of Peace, e.g. "Russian UTF8".
    pub fn from_setting(s: &str) -> Self {
        if s.to_lowercase().starts_with("russian") { Lang::Ru } else { Lang::En }
    }
    pub fn pick(self, en: &'static str, ru: &'static str) -> &'static str {
        match self { Lang::En => en, Lang::Ru => ru }
    }
}

pub fn filter(l: Lang, f: Filter) -> &'static str {
    use Filter::*;
    match f {
        Peak => l.pick("Peak", "Пиковый"),
        LowPass => l.pick("Low pass", "Нижних частот"),
        HighPass => l.pick("High pass", "Верхних частот"),
        BandPass => l.pick("Band pass", "Полосовой"),
        LowShelf => l.pick("Low shelf", "Нижняя полка"),
        HighShelf => l.pick("High shelf", "Верхняя полка"),
        Notch => l.pick("Notch", "Режекторный"),
        AllPass => l.pick("All pass", "Фазовый"),
        LowShelfSlope => l.pick("Low shelf, dB slope", "Нижняя полка, наклон дБ"),
        HighShelfSlope => l.pick("High shelf, dB slope", "Верхняя полка, наклон дБ"),
        ButterworthLow => l.pick("Butterworth low pass", "Баттерворт НЧ"),
        ButterworthHigh => l.pick("Butterworth high pass", "Баттерворт ВЧ"),
        LinkwitzLow => l.pick("Linkwitz-Riley low pass", "Линквиц-Райли НЧ"),
        LinkwitzHigh => l.pick("Linkwitz-Riley high pass", "Линквиц-Райли ВЧ"),
        LowShelfCenterQ => l.pick("Low shelf, center Q", "Нижняя полка, центр, Q"),
        HighShelfCenterQ => l.pick("High shelf, center Q", "Верхняя полка, центр, Q"),
        LowShelfQ => l.pick("Low shelf, corner Q", "Нижняя полка, край, Q"),
        HighShelfQ => l.pick("High shelf, corner Q", "Верхняя полка, край, Q"),
    }
}
