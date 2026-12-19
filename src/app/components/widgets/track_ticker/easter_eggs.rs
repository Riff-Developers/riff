//! Easter egg animations for the playback bar.

use gettextrs::gettext;
use gtk::glib;

const EGG_CHANCE: i32 = 250; // 1 out 250 chance, on average once an hour
const HOLIDAY_EGG_CHANCE: i32 = 25;

#[derive(Clone, Copy, Debug)]
pub enum EasterEgg {
    Fish,
    Notes,
    TRex,
    Snail,
    Christmas,
    NewYear,
    GnomeBirthday,
}

impl EasterEgg {
    const ALL: [Self; 4] = [Self::Fish, Self::Notes, Self::TRex, Self::Snail];

    #[cfg(debug_assertions)]
    pub const EVERY: [Self; 7] = [
        Self::Fish,
        Self::Notes,
        Self::TRex,
        Self::Snail,
        Self::Christmas,
        Self::NewYear,
        Self::GnomeBirthday,
    ];

    pub fn random() -> Self {
        Self::ALL[glib::random_int_range(0, Self::ALL.len() as i32) as usize]
    }

    pub fn roll() -> Option<Self> {
        let holiday =
            Self::holiday().filter(|_| glib::random_int_range(0, HOLIDAY_EGG_CHANCE) == 0);
        holiday.or_else(|| (glib::random_int_range(0, EGG_CHANCE) == 0).then(Self::random))
    }

    fn holiday() -> Option<Self> {
        let today = glib::DateTime::now_local().ok()?;
        match (today.month(), today.day_of_month()) {
            (12, 25) => Some(Self::Christmas),
            (1, 1) => Some(Self::NewYear),
            (8, 15) => Some(Self::GnomeBirthday),
            _ => None,
        }
    }

    pub fn frame_ms(self) -> u64 {
        match self {
            Self::Fish => 120,
            Self::Notes => 300,
            Self::TRex => 130,
            Self::Snail => 450,
            Self::Christmas => 350,
            Self::NewYear => 180,
            Self::GnomeBirthday => 120,
        }
    }

    pub fn frames(self) -> Vec<String> {
        let frames = match self {
            Self::Fish => fish(),
            Self::Notes => notes(),
            Self::TRex => t_rex(),
            Self::Snail => snail(),
            Self::Christmas => christmas(),
            Self::NewYear => new_year(),
            Self::GnomeBirthday => gnome_birthday(),
        };
        frames
            .into_iter()
            .map(|frame| format!("<span font_family=\"monospace\">{frame}</span>"))
            .collect()
    }
}

fn gap(cells: usize) -> String {
    " ".repeat(cells)
}

fn raised(text: &str, up: bool) -> String {
    if up {
        format!("<span rise=\"6pt\">{text}</span>")
    } else {
        text.to_string()
    }
}

fn fish() -> Vec<String> {
    const WINDOW: usize = 32;
    let school = ["<°)))><"; 3].join(&gap(3));
    let len = school.chars().count() + 2;
    (0..=WINDOW + len)
        .map(|k| {
            let bubble = if k % 4 < 2 { "°" } else { "o" };
            let line: Vec<char> = format!("{}{school} {bubble}{}", gap(WINDOW), gap(WINDOW))
                .chars()
                .collect();
            let frame: String = line[k..k + WINDOW].iter().collect();
            glib::markup_escape_text(&frame).to_string()
        })
        .collect()
}

fn notes() -> Vec<String> {
    (0..16)
        .map(|k| {
            ["♪", "♫", "♬", "♪"]
                .iter()
                .enumerate()
                .map(|(i, note)| raised(note, (k + i) % 2 == 0))
                .collect::<Vec<_>>()
                .join(&gap(3))
        })
        .collect()
}

fn t_rex() -> Vec<String> {
    const TRACK: usize = 20;
    const DINO: usize = 14;
    const JUMP: &str = "11pt";
    let headroom = format!("<span rise=\"{JUMP}\"> </span>");
    let pass = (0..=TRACK - 2).filter(|&c| c != DINO - 1).map(move |c| {
        let dino = if c == DINO - 2 || c == DINO {
            format!("<span rise=\"{JUMP}\">🦖</span>")
        } else {
            "🦖".to_string()
        };
        if c < DINO {
            format!(
                "{}🌵{}{dino}{}{headroom}",
                gap(c),
                gap(DINO - c - 2),
                gap(TRACK - DINO)
            )
        } else {
            format!(
                "{}{dino}{}🌵{}{headroom}",
                gap(DINO),
                gap(c - DINO),
                gap(TRACK - c - 2)
            )
        }
    });
    pass.clone().chain(pass).collect()
}

fn snail() -> Vec<String> {
    const TRACK: usize = 18;
    (0..=TRACK)
        .rev()
        .map(|i| {
            let trail = "·".repeat(TRACK - i);
            format!("{}🐌<span alpha=\"40%\">{trail}</span>", gap(i))
        })
        .collect()
}

fn christmas() -> Vec<String> {
    // translators: Shown on Christmas Day in a short animation with a snowman and a Christmas tree, in place of the playing track's title.
    let greeting = glib::markup_escape_text(&gettext("Happy Christmas")).to_string();
    let snow = |k: usize| {
        ["❄", "❅", "❆"]
            .iter()
            .enumerate()
            .map(|(i, flake)| raised(flake, (k + i).is_multiple_of(2)))
            .collect::<Vec<_>>()
            .join(" ")
    };
    (0..16)
        .map(|k| format!("{} ⛄ {greeting} 🎄 {}", snow(k), snow(k + 1)))
        .collect()
}

fn new_year() -> Vec<String> {
    const STAGES: [(&str, &str, &str); 10] = [
        (" ", "-5pt", "100%"),
        ("·", "-3pt", "100%"),
        ("·", "0pt", "100%"),
        ("·", "3pt", "100%"),
        ("✸", "5pt", "100%"),
        ("✺", "5pt", "100%"),
        ("✹", "4pt", "90%"),
        ("✧", "3pt", "60%"),
        ("·", "1pt", "35%"),
        (" ", "-5pt", "100%"),
    ];
    const COLORS: [&str; 4] = ["#e5a50a", "#e01b24", "#3584e4", "#9141ac"];
    // translators: Shown on New Year's Day in a short animation with fireworks, in place of the playing track's title.
    let greeting = glib::markup_escape_text(&gettext("Happy New Year")).to_string();
    let headroom = "<span rise=\"5pt\"> </span><span rise=\"-5pt\"> </span>";
    let firework = |k: usize, offset: usize, color: &str| {
        let (glyph, rise, alpha) = STAGES[(k + offset) % STAGES.len()];
        format!("<span rise=\"{rise}\" foreground=\"{color}\" alpha=\"{alpha}\">{glyph}</span>")
    };
    (0..STAGES.len() * 3)
        .map(|k| {
            format!(
                "{} {} {greeting} {} {}{headroom}",
                firework(k, 0, COLORS[0]),
                firework(k, 6, COLORS[1]),
                firework(k, 3, COLORS[2]),
                firework(k, 8, COLORS[3]),
            )
        })
        .collect()
}

fn gnome_birthday() -> Vec<String> {
    const REACH: i32 = 6;
    const HOLD_FRAMES: usize = 25;
    // translators: Shown on GNOME's birthday (August 15) in place of the playing track's title.
    let greeting = glib::markup_escape_text(&gettext("Happy Birthday GNOME")).to_string();
    let headroom = format!("<span rise=\"{REACH}pt\"> </span><span rise=\"-{REACH}pt\"> </span>");
    (-REACH..=REACH)
        .chain(std::iter::repeat_n(REACH, HOLD_FRAMES))
        .map(|rise| format!("<span rise=\"{rise}pt\">🎈</span> {greeting} 🎂{headroom}"))
        .collect()
}
