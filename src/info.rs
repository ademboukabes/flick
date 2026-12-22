//! Reads how a photo was taken.

use std::io::Cursor;

use exif::{DateTime, Exif, In, Reader, Tag, Value};

/// Longest text accepted from a file, in characters.
const MAX_LENGTH: usize = 60;

/// What the camera wrote about a photo. Many shared photos have nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Info {
    /// When the photo was taken, in local time.
    pub taken: Option<Taken>,
    /// Brand and model of the camera or phone.
    pub camera: Option<String>,
    /// Aperture, shutter speed, sensitivity and focal length, when known.
    pub settings: Vec<String>,
}

/// Date and time shown by the clock of the camera.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Taken {
    /// Year, with four digits.
    pub year: u16,
    /// Month from 1 to 12.
    pub month: u8,
    /// Day from 1 to 31.
    pub day: u8,
    /// Hour from 0 to 23.
    pub hour: u8,
    /// Minute from 0 to 59.
    pub minute: u8,
    /// Second from 0 to 59.
    pub second: u8,
}

impl Taken {
    /// Tells whether two photos were taken on the same day, at most `seconds` apart.
    #[must_use]
    pub fn is_within(self, seconds: u32, other: Self) -> bool {
        let date = |taken: Self| (taken.year, taken.month, taken.day);
        let time = |taken: Self| {
            let minutes = 60 * u32::from(taken.hour) + u32::from(taken.minute);
            60 * minutes + u32::from(taken.second)
        };
        date(self) == date(other) && time(self).abs_diff(time(other)) <= seconds
    }
}

impl Info {
    /// Reads the metadata of an encoded photo, empty when absent or invalid.
    #[must_use]
    pub fn of_photo(encoded: &[u8]) -> Self {
        Reader::new()
            .read_from_container(&mut Cursor::new(encoded))
            .map(|exif| Self::of_exif(&exif))
            .unwrap_or_default()
    }

    fn of_exif(exif: &Exif) -> Self {
        let setting = |tag, prefix: &str| {
            let field = exif.get_field(tag, In::PRIMARY)?;
            let value = field.display_value().with_unit(exif).to_string();
            Some(format!("{prefix}{}", shortened(&value)?))
        };
        let settings = [
            (Tag::FNumber, ""),
            (Tag::ExposureTime, ""),
            (Tag::PhotographicSensitivity, "ISO "),
            (Tag::FocalLength, ""),
        ];
        Self {
            taken: taken(exif),
            camera: camera(text(exif, Tag::Make), text(exif, Tag::Model)),
            settings: settings
                .into_iter()
                .filter_map(|(tag, prefix)| setting(tag, prefix))
                .collect(),
        }
    }
}

fn taken(exif: &Exif) -> Option<Taken> {
    let field = exif.get_field(Tag::DateTimeOriginal, In::PRIMARY)?;
    let Value::Ascii(lines) = &field.value else {
        return None;
    };
    let date = DateTime::from_ascii(lines.first()?).ok()?;
    // Cameras whose clock was never set write zeros.
    (date.year > 0 && date.month > 0 && date.day > 0).then_some(Taken {
        year: date.year,
        month: date.month,
        day: date.day,
        hour: date.hour,
        minute: date.minute,
        second: date.second,
    })
}

fn text(exif: &Exif, tag: Tag) -> Option<String> {
    match &exif.get_field(tag, In::PRIMARY)?.value {
        Value::Ascii(lines) => shortened(&String::from_utf8_lossy(lines.first()?)),
        _ => None,
    }
}

/// Cleans a text from a file, which may hold anything.
fn shortened(text: &str) -> Option<String> {
    let printable = text.chars().filter(|letter| !letter.is_control());
    let text: String = printable.take(MAX_LENGTH).collect();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// Joins brand and model, as many models already start with the brand.
fn camera(make: Option<String>, model: Option<String>) -> Option<String> {
    match (make, model) {
        (Some(make), Some(model)) => {
            let brand = make.split_whitespace().next()?.to_lowercase();
            if model.to_lowercase().starts_with(&brand) {
                Some(model)
            } else {
                Some(format!("{make} {model}"))
            }
        }
        (make, model) => model.or(make),
    }
}

#[cfg(test)]
mod tests {
    use exif::experimental::Writer;
    use exif::{Field, Rational};

    use super::*;

    fn of_fields(fields: Vec<(Tag, Value)>) -> Info {
        let fields: Vec<_> = fields
            .into_iter()
            .map(|(tag, value)| Field {
                tag,
                ifd_num: In::PRIMARY,
                value,
            })
            .collect();
        let mut writer = Writer::new();
        for field in &fields {
            writer.push_field(field);
        }
        let mut encoded = Cursor::new(Vec::new());
        writer.write(&mut encoded, false).unwrap();
        Info::of_exif(&Reader::new().read_raw(encoded.into_inner()).unwrap())
    }

    fn ascii(text: &str) -> Value {
        Value::Ascii(vec![text.into()])
    }

    #[test]
    fn metadata_is_read() {
        let ratio = |num, denom| Value::Rational(vec![Rational { num, denom }]);
        let info = of_fields(vec![
            (Tag::Make, ascii("Apple")),
            (Tag::Model, ascii("iPhone 15")),
            (Tag::DateTimeOriginal, ascii("2026:08:12 14:03:59")),
            (Tag::FNumber, ratio(16, 10)),
            (Tag::ExposureTime, ratio(1, 120)),
            (Tag::PhotographicSensitivity, Value::Short(vec![64])),
        ]);
        assert_eq!(info.camera.as_deref(), Some("Apple iPhone 15"));
        assert_eq!(info.settings, ["f/1.6", "1/120 s", "ISO 64"]);
        let taken = Taken {
            year: 2026,
            month: 8,
            day: 12,
            hour: 14,
            minute: 3,
            second: 59,
        };
        assert_eq!(info.taken, Some(taken));
    }

    #[test]
    fn close_times_are_compared_across_minutes() {
        let at = |day, minute, second| Taken {
            year: 2026,
            month: 8,
            day,
            hour: 14,
            minute,
            second,
        };
        assert!(at(12, 3, 58).is_within(10, at(12, 4, 8)));
        assert!(!at(12, 3, 58).is_within(10, at(12, 4, 9)));
        assert!(!at(12, 3, 58).is_within(10, at(13, 3, 58)));
    }

    #[test]
    fn missing_or_unset_metadata_is_left_out() {
        assert_eq!(Info::of_photo(b"not a photo"), Info::default());
        let info = of_fields(vec![
            (Tag::Model, ascii("  ")),
            (Tag::DateTimeOriginal, ascii("0000:00:00 00:00:00")),
        ]);
        assert_eq!(info, Info::default());
    }

    #[test]
    fn the_brand_is_not_repeated() {
        let camera = |make: &str, model: &str| camera(Some(make.into()), Some(model.into()));
        let canon = camera("Canon", "Canon EOS R6");
        assert_eq!(canon.as_deref(), Some("Canon EOS R6"));
        let nikon = camera("NIKON CORPORATION", "NIKON Z 6");
        assert_eq!(nikon.as_deref(), Some("NIKON Z 6"));
    }

    #[test]
    fn texts_from_files_are_cleaned() {
        assert_eq!(shortened("a\n\tb\0").as_deref(), Some("ab"));
        assert_eq!(shortened(&"x".repeat(999)).unwrap().len(), MAX_LENGTH);
    }
}
