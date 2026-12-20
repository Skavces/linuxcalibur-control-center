#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Icons {
    pub effects: [char; 4],
    pub led: char,
    pub palette: char,
    pub add: char,
    pub logo: char,
    pub temperature: char,
    pub fan: char,
    pub dot: char,
    pub accent: char,
    pub separator: char,
}

impl Icons {
    const NERD: Self = Self {
        effects: ['\u{F05A8}', '\u{F059D}', '\u{F049F}', '\u{F078D}'],
        led: '\u{F1051}',
        palette: '\u{F03D8}',
        add: '\u{F0415}',
        logo: '\u{F0C2A}',
        temperature: '\u{F050F}',
        fan: '\u{F0210}',
        dot: '●',
        accent: '▌',
        separator: '·',
    };
    const ASCII: Self = Self {
        effects: ['*', '~', 'x', '='],
        led: 'o',
        palette: '#',
        add: '+',
        logo: 'V',
        temperature: 'T',
        fan: 'F',
        dot: 'o',
        accent: '|',
        separator: '|',
    };
    pub fn select(mode: Option<&str>) -> Self {
        match mode {
            Some("ascii") => Self::ASCII,
            Some("unicode") => Self {
                effects: ['☼', '≋', '⇄', '∿'],
                led: '◉',
                palette: '⋄',
                add: '+',
                logo: '▾',
                temperature: 'T',
                fan: 'F',
                dot: '∙',
                accent: '❘',
                separator: '⋅',
            },
            _ => Self::NERD,
        }
    }
}
