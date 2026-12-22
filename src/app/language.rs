//! Every text shown by Flick, in each language.

use std::error::Error;

use crate::decode::DecodeError;
use crate::disposal::{Destination, FOLDER_NAME, Failure};
use crate::info::Taken;
use crate::photo_list::OpenError;
use crate::triage::Counts;

/// Language of the interface.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Language {
    /// Used when the language of the system is not available.
    #[default]
    English,
    /// French.
    French,
}

/// Texts that never change. Those with a number are methods of [`Language`].
pub(super) struct Texts {
    pub(super) key_space: &'static str,
    pub(super) key_enter: &'static str,
    pub(super) key_escape: &'static str,
    pub(super) key_delete: &'static str,

    pub(super) cannot_start: &'static str,
    pub(super) welcome: &'static str,
    pub(super) welcome_detail: &'static str,
    pub(super) drop_hint: &'static str,
    pub(super) open_folder: &'static str,

    pub(super) keep: &'static str,
    pub(super) reject: &'static str,
    pub(super) undo: &'static str,
    pub(super) zoom: &'static str,
    pub(super) full_screen: &'static str,
    pub(super) details: &'static str,
    pub(super) kept: &'static str,
    pub(super) rejected: &'static str,
    pub(super) undecided: &'static str,
    pub(super) not_saved: &'static str,
    pub(super) cannot_be_shown: &'static str,

    pub(super) compare: &'static str,
    pub(super) preparing_comparison: &'static str,
    pub(super) nothing_to_compare: &'static str,
    pub(super) choose_best: &'static str,
    pub(super) keep_this: &'static str,
    pub(super) keep_all: &'static str,
    pub(super) reject_all: &'static str,

    pub(super) review: &'static str,
    pub(super) back_to_photos: &'static str,
    pub(super) unreadable: &'static str,
    pub(super) nothing_rejected: &'static str,
    pub(super) nothing_rejected_detail: &'static str,

    pub(super) ask_detail: &'static str,
    pub(super) send: &'static str,
    pub(super) cancel: &'static str,
    pub(super) moving: &'static str,
    pub(super) please_wait: &'static str,
    pub(super) close: &'static str,
    pub(super) leave_in_place: &'static str,
}

const ENGLISH: Texts = Texts {
    key_space: "Space",
    key_enter: "Enter",
    key_escape: "Esc",
    key_delete: "Del",

    cannot_start: "Flick cannot open its window. Updating your graphics driver may help.",
    welcome: "Sort your photos in minutes",
    welcome_detail: "Keep or reject each photo with one key. Nothing is deleted without asking you.",
    drop_hint: "or drop a photo or a folder here",
    open_folder: "Open a folder",

    keep: "Keep",
    reject: "Reject",
    undo: "Undo",
    zoom: "Zoom",
    full_screen: "Full screen",
    details: "Details",
    kept: "Kept",
    rejected: "Rejected",
    undecided: "Undecided",
    not_saved: "Decisions are not being saved",
    cannot_be_shown: "This photo cannot be shown",

    compare: "Compare",
    preparing_comparison: "Looking for similar photos…",
    nothing_to_compare: "No other photo to compare next to this one",
    choose_best: "Choose the best one: the others will be rejected",
    keep_this: "Keep this one",
    keep_all: "Keep all",
    reject_all: "Reject all",

    review: "Review",
    back_to_photos: "Back to photos",
    unreadable: "Unreadable",
    nothing_rejected: "No rejected photo",
    nothing_rejected_detail: "Rejected photos will be listed here",

    ask_detail: "You can restore them from there. Other photos are not touched.",
    send: "Send to the Recycle Bin",
    cancel: "Cancel",
    moving: "Moving rejected photos",
    please_wait: "Please wait",
    close: "Close",
    leave_in_place: "Leave them in place",
};

const FRENCH: Texts = Texts {
    key_space: "Espace",
    key_enter: "Entrée",
    key_escape: "Échap",
    key_delete: "Suppr",

    cannot_start: "Flick ne peut pas ouvrir sa fenêtre. Mettre à jour le pilote graphique peut aider.",
    welcome: "Triez vos photos en quelques minutes",
    welcome_detail: "Gardez ou écartez chaque photo d’une touche. Rien n’est supprimé sans vous demander.",
    drop_hint: "ou déposez une photo ou un dossier ici",
    open_folder: "Ouvrir un dossier",

    keep: "Garder",
    reject: "Écarter",
    undo: "Annuler",
    zoom: "Zoom",
    full_screen: "Plein écran",
    details: "Infos",
    kept: "Gardée",
    rejected: "Écartée",
    undecided: "À trier",
    not_saved: "Les décisions ne sont pas enregistrées",
    cannot_be_shown: "Impossible d’afficher cette photo",

    compare: "Comparer",
    preparing_comparison: "Recherche des photos semblables…",
    nothing_to_compare: "Aucune autre photo à comparer à côté de celle-ci",
    choose_best: "Choisissez la meilleure : les autres seront écartées",
    keep_this: "Garder celle-ci",
    keep_all: "Tout garder",
    reject_all: "Tout écarter",

    review: "Bilan",
    back_to_photos: "Retour aux photos",
    unreadable: "Illisible",
    nothing_rejected: "Aucune photo écartée",
    nothing_rejected_detail: "Les photos écartées apparaîtront ici",

    ask_detail: "Vous pourrez les restaurer. Les autres photos ne sont pas touchées.",
    send: "Mettre à la corbeille",
    cancel: "Annuler",
    moving: "Déplacement des photos écartées",
    please_wait: "Veuillez patienter",
    close: "Fermer",
    leave_in_place: "Les laisser en place",
};

impl Language {
    /// Follows the language of the system, or falls back to English.
    #[must_use]
    pub fn of_system() -> Self {
        sys_locale::get_locale().map_or(Self::default(), |locale| Self::of_locale(&locale))
    }

    fn of_locale(locale: &str) -> Self {
        let language = locale.split(['-', '_']).next().unwrap_or_default();
        if language.eq_ignore_ascii_case("fr") {
            Self::French
        } else {
            Self::English
        }
    }

    pub(super) fn texts(self) -> &'static Texts {
        match self {
            Self::English => &ENGLISH,
            Self::French => &FRENCH,
        }
    }

    pub(super) fn photos(self, count: usize) -> String {
        // French uses the singular for zero.
        let is_plural = match self {
            Self::English => count != 1,
            Self::French => count > 1,
        };
        format!("{count} photo{}", if is_plural { "s" } else { "" })
    }

    pub(super) fn counts(self, counts: Counts) -> String {
        let Counts {
            kept,
            rejected,
            undecided,
        } = counts;
        match self {
            Self::English => format!("{kept} kept   {rejected} rejected   {undecided} left"),
            Self::French => format!(
                "{kept} gardée{}   {rejected} écartée{}   {undecided} à trier",
                plural(kept),
                plural(rejected),
            ),
        }
    }

    /// Formats a size like Explorer: powers of 1024 and one decimal.
    pub(super) fn size(self, bytes: u64) -> String {
        let (one, units, separator) = match self {
            Self::English => ("bytes", ["KB", "MB", "GB", "TB"], '.'),
            Self::French => ("octets", ["Ko", "Mo", "Go", "To"], ','),
        };
        if bytes < 1024 {
            return format!("{bytes} {one}");
        }
        let mut unit = 0;
        let mut scale: u64 = 1024;
        while bytes / scale >= 1024 && unit + 1 < units.len() {
            scale *= 1024;
            unit += 1;
        }
        let tenths = bytes % scale * 10 / scale;
        format!("{}{separator}{tenths} {}", bytes / scale, units[unit])
    }

    /// Formats the size of a photo, such as `4032 × 3024 (12.2 MP)`.
    pub(super) fn dimensions(self, width: f32, height: f32) -> String {
        let megapixels = format!("{:.1}", width * height / 1e6);
        match self {
            Self::English => format!("{width} × {height} ({megapixels} MP)"),
            Self::French => {
                let megapixels = megapixels.replace('.', ",");
                format!("{width} × {height} ({megapixels} Mpx)")
            }
        }
    }

    pub(super) fn taken(self, taken: Taken) -> String {
        let Taken {
            year,
            month,
            day,
            hour,
            minute,
            second: _,
        } = taken;
        match self {
            // Countries that speak English disagree on the order of other formats.
            Self::English => format!("{year}-{month:02}-{day:02} at {hour:02}:{minute:02}"),
            Self::French => format!("{day:02}/{month:02}/{year} à {hour:02}:{minute:02}"),
        }
    }

    pub(super) fn to_free(self, bytes: u64) -> String {
        let size = self.size(bytes);
        match self {
            Self::English => format!("{size} to free"),
            Self::French => format!("{size} à libérer"),
        }
    }

    pub(super) fn changed(self, count: usize) -> String {
        let photos = self.photos(count);
        match self {
            Self::English => format!("{photos} changed: decide again"),
            Self::French => format!("{photos} modifiée{} : à trier de nouveau", plural(count)),
        }
    }

    pub(super) fn send_photos(self, count: usize) -> String {
        let photos = self.photos(count);
        match self {
            Self::English => format!("Send {photos} to the Recycle Bin"),
            Self::French => format!("Mettre {photos} à la corbeille"),
        }
    }

    pub(super) fn ask(self, count: usize, bytes: u64) -> String {
        let (photos, size) = (self.photos(count), self.size(bytes));
        match self {
            Self::English => format!("Send {photos} ({size}) to the Recycle Bin?"),
            Self::French => format!("Mettre {photos} ({size}) à la corbeille ?"),
        }
    }

    pub(super) fn moved(self, count: usize, destination: Destination) -> String {
        let photos = self.photos(count);
        let s = plural(count);
        match (self, destination) {
            (Self::English, Destination::RecycleBin) => format!("{photos} sent to the Recycle Bin"),
            (Self::English, Destination::Folder) => format!("{photos} moved to {FOLDER_NAME}"),
            (Self::French, Destination::RecycleBin) => format!("{photos} mise{s} à la corbeille"),
            (Self::French, Destination::Folder) => {
                format!("{photos} déplacée{s} dans {FOLDER_NAME}")
            }
        }
    }

    pub(super) fn moved_detail(self, destination: Destination) -> &'static str {
        match (self, destination) {
            (Self::English, Destination::RecycleBin) => {
                "Restore them from there if you change your mind, or empty it to free the space."
            }
            (Self::English, Destination::Folder) => {
                "This folder is next to your photos. Delete it yourself to free the space."
            }
            (Self::French, Destination::RecycleBin) => {
                "Restaurez-les si vous changez d’avis, ou videz la corbeille pour libérer l’espace."
            }
            (Self::French, Destination::Folder) => {
                "Ce dossier est à côté de vos photos. Supprimez-le vous-même pour libérer l’espace."
            }
        }
    }

    pub(super) fn not_moved(self, count: usize) -> String {
        let photos = self.photos(count);
        match self {
            Self::English => format!("{photos} left in place:"),
            Self::French => format!("{photos} laissée{} en place :", plural(count)),
        }
    }

    pub(super) fn use_folder(self, count: usize) -> String {
        let photos = self.photos(count);
        match self {
            Self::English => format!("Move {photos} to {FOLDER_NAME}"),
            Self::French => format!("Déplacer {photos} dans {FOLDER_NAME}"),
        }
    }

    /// Explains why a photo was left in place. Windows translates its own errors.
    pub(super) fn failure(self, failure: &Failure) -> String {
        match (self, failure) {
            (Self::English, _) | (_, Failure::System(_)) => failure.to_string(),
            (Self::French, Failure::Changed) => "modifiée depuis votre décision".to_owned(),
            (Self::French, Failure::Missing) => "n’est plus dans le dossier".to_owned(),
            (Self::French, Failure::NoRecycleBin) => {
                "la corbeille ne peut pas la prendre".to_owned()
            }
            (Self::French, Failure::Interrupted) => "opération interrompue".to_owned(),
        }
    }

    pub(super) fn open_error(self, error: &OpenError) -> String {
        match (self, error) {
            (Self::English, _) => describe(error),
            (Self::French, OpenError::Unreadable { path, source }) => {
                format!("Impossible de lire {} : {source}", path.display())
            }
            (Self::French, OpenError::Unsupported(path)) => {
                format!("Format non pris en charge : {}", path.display())
            }
            (Self::French, OpenError::Empty(path)) => {
                format!("Aucune photo dans {}", path.display())
            }
        }
    }

    pub(super) fn decode_error(self, error: &DecodeError) -> String {
        let damaged = |format| format!("Fichier {format} abîmé ou non pris en charge");
        match (self, error) {
            (Self::English, _) => describe(error),
            (Self::French, DecodeError::Read(cause)) => {
                format!("Impossible de lire le fichier : {cause}")
            }
            (Self::French, DecodeError::UnknownFormat) => "Format non pris en charge".to_owned(),
            (Self::French, DecodeError::Jpeg(_)) => damaged("JPEG"),
            (Self::French, DecodeError::Png(_)) => damaged("PNG"),
            (Self::French, DecodeError::WebP) => damaged("WebP"),
            (Self::French, DecodeError::Heic(_)) => damaged("HEIC"),
            (Self::French, DecodeError::Buffer(_) | DecodeError::Resize(_)) => {
                "Taille de photo inutilisable".to_owned()
            }
        }
    }
}

/// Returns the ending of a French word.
fn plural(count: usize) -> &'static str {
    if count > 1 { "s" } else { "" }
}

/// Formats an error with its causes.
fn describe(error: &dyn Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_follows_the_system() {
        for locale in ["fr", "fr-FR", "fr_CA.UTF-8", "FR-be"] {
            assert_eq!(Language::of_locale(locale), Language::French);
        }
        for locale in ["en-US", "de-DE", "fry-NL", ""] {
            assert_eq!(Language::of_locale(locale), Language::English);
        }
    }

    #[test]
    fn sizes_use_the_largest_fitting_unit() {
        let size = |bytes| Language::English.size(bytes);
        assert_eq!(size(0), "0 bytes");
        assert_eq!(size(1023), "1023 bytes");
        assert_eq!(size(1536), "1.5 KB");
        assert_eq!(size(1024 * 1024 - 1), "1023.9 KB");
        assert_eq!(size(5 << 30), "5.0 GB");
        assert_eq!(size(u64::MAX), "16777215.9 TB");
        assert_eq!(Language::French.size(1536), "1,5 Ko");
    }

    #[test]
    fn details_follow_the_language() {
        let taken = Taken {
            year: 2026,
            month: 8,
            day: 5,
            hour: 9,
            minute: 3,
            second: 59,
        };
        assert_eq!(Language::English.taken(taken), "2026-08-05 at 09:03");
        assert_eq!(Language::French.taken(taken), "05/08/2026 à 09:03");
        let dimensions = Language::French.dimensions(4032.0, 3024.0);
        assert_eq!(dimensions, "4032 × 3024 (12,2 Mpx)");
    }

    #[test]
    fn numbers_agree_with_their_words() {
        assert_eq!(Language::English.photos(0), "0 photos");
        assert_eq!(Language::French.photos(0), "0 photo");
        assert_eq!(Language::English.photos(1), "1 photo");
        let moved = |count| Language::French.moved(count, Destination::RecycleBin);
        assert_eq!(moved(1), "1 photo mise à la corbeille");
        assert_eq!(moved(2), "2 photos mises à la corbeille");
    }
}
