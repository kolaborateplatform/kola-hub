//! The starting designs: a blank page and four simple ones in the brand colours. They hold text and
//! shapes only, stay inside the page, and keep text at least [`TEXT_MARGIN`] from every edge.

use serde::{Deserialize, Serialize};

use crate::model::{Align, Design, Item, ItemBody, Page};
use crate::page::PageSize;
use crate::paint::{Cap, Colour, Join};

/// The least space between text and the edge of the page.
pub const TEXT_MARGIN: i32 = 100;
/// What a bulk certificate run replaces with each person's name.
pub const NAME_FIELD: &str = "{Name}";

/// Which starting design to make.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Template {
    /// An empty A4 page.
    Blank,
    /// A big poster for an event.
    Poster,
    /// A flyer with a few points and a contact band.
    Flyer,
    /// A certificate with a place for a name.
    Certificate,
    /// A square picture for social media.
    Social,
}

/// Hands out item ids in order.
struct Builder {
    items: Vec<Item>,
}

struct Words<'a> {
    text: &'a str,
    size: i32,
    bold: bool,
    align: Align,
    color: Colour,
}

impl Builder {
    fn push(&mut self, rect: [i32; 4], body: ItemBody) {
        let id = u32::try_from(self.items.len() + 1).unwrap_or(u32::MAX);
        self.items.push(Item::new(id, rect, body));
    }

    fn text(&mut self, rect: [i32; 4], words: Words<'_>) {
        self.push(
            rect,
            ItemBody::Text {
                text: words.text.to_owned(),
                size: words.size,
                bold: words.bold,
                align: words.align,
                color: words.color,
            },
        );
    }

    fn rect(&mut self, rect: [i32; 4], fill: Colour) {
        self.push(
            rect,
            ItemBody::Rect {
                fill: Some(fill.into()),
                stroke: None,
                stroke_width: 0,
                join: Join::default(),
            },
        );
    }

    fn frame(&mut self, rect: [i32; 4], stroke: Colour, width: i32) {
        self.push(
            rect,
            ItemBody::Rect {
                fill: None,
                stroke: Some(stroke.into()),
                stroke_width: width,
                join: Join::default(),
            },
        );
    }

    fn ellipse(&mut self, rect: [i32; 4], fill: Colour) {
        self.push(
            rect,
            ItemBody::Ellipse {
                fill: Some(fill.into()),
                stroke: None,
                stroke_width: 0,
            },
        );
    }

    fn line(&mut self, rect: [i32; 4], color: Colour, width: i32) {
        self.push(
            rect,
            ItemBody::Line {
                color,
                stroke_width: width,
                flip: false,
                reverse: false,
                cap: Cap::default(),
                from: None,
                to: None,
                start_arrow: false,
                end_arrow: false,
            },
        );
    }
}

fn words(text: &str, size: i32, bold: bool, align: Align, color: Colour) -> Words<'_> {
    Words {
        text,
        size,
        bold,
        align,
        color,
    }
}

fn poster(b: &mut Builder) {
    use Align::{Center, Left};
    use Colour::{Green, GreenDark, GreenLight, Grey, White, Yellow};
    b.rect([0, 0, 2100, 1200], Green);
    b.rect([0, 1200, 2100, 80], Yellow);
    b.ellipse([1500, 1550, 450, 450], GreenLight);
    b.text(
        [150, 300, 1800, 540],
        words("Event title", 260, true, Center, White),
    );
    b.text(
        [150, 880, 1800, 200],
        words("A short line about the event", 90, false, Center, White),
    );
    b.text(
        [150, 1500, 1300, 300],
        words("Saturday 14 March, 10:00", 100, true, Left, GreenDark),
    );
    b.text(
        [150, 1850, 1300, 400],
        words("Market hall\nMain road", 110, false, Left, Grey),
    );
    b.line([150, 2450, 1800, 0], GreenLight, 10);
    b.text(
        [150, 2550, 1800, 200],
        words("Everyone is welcome", 90, false, Left, GreenDark),
    );
}

fn flyer(b: &mut Builder) {
    use Align::Left;
    use Colour::{Green, GreenDark, GreenLight, Grey, White, Yellow};
    b.rect([0, 0, 2100, 800], GreenDark);
    b.rect([0, 800, 2100, 60], Yellow);
    b.text(
        [150, 250, 1800, 400],
        words("What we offer", 200, true, Left, White),
    );
    b.text(
        [150, 1000, 1800, 160],
        words("First point", 110, true, Left, GreenDark),
    );
    b.text(
        [150, 1170, 1800, 220],
        words("Say it in a sentence or two.", 80, false, Left, Grey),
    );
    b.text(
        [150, 1500, 1800, 160],
        words("Second point", 110, true, Left, GreenDark),
    );
    b.text(
        [150, 1670, 1800, 220],
        words("Say it in a sentence or two.", 80, false, Left, Grey),
    );
    b.ellipse([1500, 1950, 400, 400], GreenLight);
    b.text(
        [150, 2000, 1200, 160],
        words("Third point", 110, true, Left, GreenDark),
    );
    b.text(
        [150, 2170, 1200, 220],
        words("Say it in a sentence or two.", 80, false, Left, Grey),
    );
    b.rect([0, 2570, 2100, 400], Green);
    b.text(
        [150, 2680, 1800, 180],
        words("Phone or visit us: 000 000 000", 100, true, Left, White),
    );
}

fn certificate(b: &mut Builder) {
    use Align::Center;
    use Colour::{GreenDark, Grey, Yellow};
    b.frame([100, 100, 2770, 1900], Colour::Green, 40);
    b.frame([190, 190, 2590, 1720], Yellow, 10);
    b.text(
        [300, 330, 2370, 260],
        words("Certificate of achievement", 160, true, Center, GreenDark),
    );
    b.text(
        [300, 700, 2370, 150],
        words("This certificate is given to", 90, false, Center, Grey),
    );
    b.text(
        [300, 900, 2370, 300],
        words(NAME_FIELD, 240, true, Center, GreenDark),
    );
    b.text(
        [300, 1300, 2370, 200],
        words(
            "for taking part and finishing the course",
            90,
            false,
            Center,
            Grey,
        ),
    );
    b.line([400, 1700, 800, 0], Grey, 6);
    b.line([1770, 1700, 800, 0], Grey, 6);
    b.text(
        [400, 1740, 800, 100],
        words("Date", 70, false, Center, Grey),
    );
    b.text(
        [1770, 1740, 800, 100],
        words("Signed", 70, false, Center, Grey),
    );
}

fn social(b: &mut Builder) {
    use Align::Center;
    use Colour::{Green, GreenDark, White, Yellow};
    b.rect([0, 0, 2000, 2000], Green);
    b.ellipse([1300, 1300, 700, 700], GreenDark);
    b.rect([150, 1450, 600, 60], Yellow);
    b.text(
        [150, 350, 1700, 700],
        words("Big news today", 240, true, Center, White),
    );
    b.text(
        [150, 1150, 1700, 200],
        words("One short line to explain", 90, false, Center, White),
    );
    b.text(
        [150, 1600, 1100, 150],
        words("Find out more", 90, true, Align::Left, White),
    );
}

impl Design {
    /// A new design from a starting design, with the given title.
    pub fn from_template(template: Template, title: &str) -> Design {
        let (size, landscape) = match template {
            Template::Blank | Template::Poster | Template::Flyer => (PageSize::A4, false),
            Template::Certificate => (PageSize::A4, true),
            Template::Social => (PageSize::Square, false),
        };
        let mut builder = Builder { items: Vec::new() };
        match template {
            Template::Blank => {}
            Template::Poster => poster(&mut builder),
            Template::Flyer => flyer(&mut builder),
            Template::Certificate => certificate(&mut builder),
            Template::Social => social(&mut builder),
        }
        Design {
            title: title.to_owned(),
            pages: vec![Page {
                items: builder.items,
                ..Page::new(1, size, landscape, Colour::White)
            }],
            ..Design::default()
        }
    }
}
