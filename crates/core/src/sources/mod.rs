//! Where the track info of a CD comes from, as in PsyTags: MusicBrainz, gnudb (CDDB) and Discogs,
//! asked in the order the user set; the first that finds the disc wins. A source that is switched
//! off or lacks what it needs (Discogs without a token, gnudb without an e-mail address) is left
//! out; MusicBrainz stands in when nothing else is left, so a lookup always asks someone.

pub mod discogs;
pub mod gnudb;

use crate::settings::SourceSettings;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    MusicBrainz,
    Gnudb,
    Discogs,
}

impl Source {
    /// The order before anyone changed it.
    pub const ALL: [Source; 3] = [Source::MusicBrainz, Source::Gnudb, Source::Discogs];

    pub fn name(self) -> &'static str {
        match self {
            Source::MusicBrainz => "MusicBrainz",
            Source::Gnudb => "gnudb",
            Source::Discogs => "Discogs",
        }
    }

    pub fn from_name(name: &str) -> Option<Source> {
        Source::ALL.into_iter().find(|s| s.name() == name)
    }

    /// Whether the source has what it needs to be asked.
    pub fn set_up(self, s: &SourceSettings) -> bool {
        match self {
            Source::MusicBrainz => true,
            Source::Gnudb => gnudb::valid_email(&s.gnudb_email),
            Source::Discogs => !s.discogs_token.trim().is_empty(),
        }
    }
}

/// All sources with whether they are on, in the saved order; ones the file does not name follow
/// in their default order.
pub fn arranged(s: &SourceSettings) -> Vec<(Source, bool)> {
    let mut out: Vec<Source> = Vec::new();
    for name in &s.order {
        if let Some(src) = Source::from_name(name) {
            if !out.contains(&src) {
                out.push(src);
            }
        }
    }
    for src in Source::ALL {
        if !out.contains(&src) {
            out.push(src);
        }
    }
    out.into_iter().map(|src| (src, !s.off.iter().any(|n| n == src.name()))).collect()
}

/// Saves an order with its switches.
pub fn save_arrangement(s: &mut SourceSettings, list: &[(Source, bool)]) {
    s.order = list.iter().map(|(src, _)| src.name().to_string()).collect();
    s.off = list.iter().filter(|(_, on)| !on).map(|(src, _)| src.name().to_string()).collect();
}

/// The sources a lookup asks, in order: on and set up; MusicBrainz when none is.
pub fn ready(s: &SourceSettings) -> Vec<Source> {
    let list: Vec<Source> = arranged(s).into_iter().filter(|&(src, on)| on && src.set_up(s)).map(|(src, _)| src).collect();
    if list.is_empty() {
        vec![Source::MusicBrainz]
    } else {
        list
    }
}

/// `src` moves to the top and is switched on; the others keep their order.
pub fn put_first(s: &mut SourceSettings, src: Source) {
    let mut list: Vec<(Source, bool)> = arranged(s).into_iter().filter(|&(x, _)| x != src).collect();
    list.insert(0, (src, true));
    save_arrangement(s, &list);
}

/// Artist and album to search Discogs with: from the user or from another source's answer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Names {
    pub artist: String,
    pub album: String,
}

/// What a lookup found: the source that won and its releases, and what failed on the way.
#[derive(Debug, Default)]
pub struct Found {
    pub source: Option<Source>,
    pub list: Vec<crate::cdrip::DiscMeta>,
    /// Sources that could not be asked, with the reason in words.
    pub failed: Vec<(Source, String)>,
}

/// Asks `order` one after the other; the first with releases wins. Discogs needs names: when no
/// source asked before has given any, the other sources are asked for them first (each source is
/// asked at most once; its answer counts when its turn comes).
pub fn lookup_in_order(order: &[Source], mut ask: impl FnMut(Source, &Names) -> Result<Vec<crate::cdrip::DiscMeta>, String>) -> Found {
    let mut answers: Vec<(Source, Result<Vec<crate::cdrip::DiscMeta>, String>)> = Vec::new();
    let mut found = Found::default();
    let names_of = |answers: &[(Source, Result<Vec<crate::cdrip::DiscMeta>, String>)]| {
        answers.iter().find_map(|(_, r)| r.as_ref().ok().and_then(|l| l.first())).map(|m| Names { artist: m.artist.clone(), album: m.album.clone() })
    };
    for &src in order {
        if !answers.iter().any(|(s, _)| *s == src) {
            let names = if src == Source::Discogs {
                let mut names = names_of(&answers);
                for &other in order.iter().filter(|&&o| o != Source::Discogs) {
                    if names.is_some() {
                        break;
                    }
                    if !answers.iter().any(|(s, _)| *s == other) {
                        let r = ask(other, &Names::default());
                        answers.push((other, r));
                        names = names_of(&answers);
                    }
                }
                match names {
                    Some(n) => n,
                    None => continue,
                }
            } else {
                Names::default()
            };
            let r = ask(src, &names);
            answers.push((src, r));
        }
        let Some((_, r)) = answers.iter().find(|(s, _)| *s == src) else { continue };
        if let Ok(list) = r {
            if !list.is_empty() {
                found.source = Some(src);
                found.list = list.clone();
                break;
            }
        }
    }
    found.failed = answers.into_iter().filter_map(|(s, r)| r.err().map(|e| (s, e))).collect();
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cdrip::DiscMeta;

    fn meta(source: &str, album: &str) -> DiscMeta {
        DiscMeta { source: source.into(), artist: "Band".into(), album: album.into(), ..DiscMeta::default() }
    }

    #[test]
    fn the_first_source_that_finds_the_disc_wins() {
        let mut asked = Vec::new();
        let f = lookup_in_order(&[Source::MusicBrainz, Source::Gnudb], |s, _| {
            asked.push(s);
            Ok(if s == Source::MusicBrainz { vec![] } else { vec![meta("gnudb", "Album")] })
        });
        assert_eq!(f.source, Some(Source::Gnudb));
        assert_eq!(f.list[0].album, "Album");
        assert_eq!(asked, [Source::MusicBrainz, Source::Gnudb]);
    }

    #[test]
    fn discogs_first_gets_its_names_from_the_next_source() {
        let mut asked = Vec::new();
        let f = lookup_in_order(&[Source::Discogs, Source::MusicBrainz, Source::Gnudb], |s, names| {
            asked.push((s, names.album.clone()));
            Ok(match s {
                Source::MusicBrainz => vec![meta("MusicBrainz", "From MB")],
                Source::Discogs => vec![meta("Discogs", "From Discogs")],
                Source::Gnudb => panic!("not needed"),
            })
        });
        assert_eq!(f.source, Some(Source::Discogs));
        assert_eq!(asked, [(Source::MusicBrainz, String::new()), (Source::Discogs, "From MB".into())]);
    }

    #[test]
    fn discogs_without_a_find_falls_back_without_asking_twice() {
        let mut asked = Vec::new();
        let f = lookup_in_order(&[Source::Discogs, Source::MusicBrainz], |s, _| {
            asked.push(s);
            Ok(match s {
                Source::MusicBrainz => vec![meta("MusicBrainz", "From MB")],
                _ => vec![],
            })
        });
        assert_eq!(f.source, Some(Source::MusicBrainz));
        assert_eq!(asked, [Source::MusicBrainz, Source::Discogs], "MusicBrainz once");
    }

    #[test]
    fn discogs_without_names_is_skipped_and_failures_are_reported() {
        let f = lookup_in_order(&[Source::Discogs, Source::Gnudb], |s, _| match s {
            Source::Gnudb => Err("gnudb not reachable".into()),
            _ => panic!("Discogs has no names to search with"),
        });
        assert_eq!(f.source, None);
        assert!(f.list.is_empty());
        assert_eq!(f.failed, vec![(Source::Gnudb, "gnudb not reachable".to_string())]);
    }

    fn settings(order: &[&str], off: &[&str]) -> SourceSettings {
        SourceSettings {
            order: order.iter().map(|s| s.to_string()).collect(),
            off: off.iter().map(|s| s.to_string()).collect(),
            discogs_token: "token".into(),
            gnudb_email: "someone@example.org".into(),
        }
    }

    #[test]
    fn the_default_order_is_musicbrainz_gnudb_discogs() {
        let s = SourceSettings::default();
        assert_eq!(arranged(&s), vec![(Source::MusicBrainz, true), (Source::Gnudb, true), (Source::Discogs, true)]);
        // without a token and an e-mail address only MusicBrainz is asked
        assert_eq!(ready(&s), vec![Source::MusicBrainz]);
    }

    #[test]
    fn a_saved_order_with_unknown_and_missing_names() {
        let s = settings(&["Discogs", "Napster", "Discogs", "MusicBrainz"], &["MusicBrainz"]);
        assert_eq!(arranged(&s), vec![(Source::Discogs, true), (Source::MusicBrainz, false), (Source::Gnudb, true)]);
        assert_eq!(ready(&s), vec![Source::Discogs, Source::Gnudb]);
    }

    #[test]
    fn sources_without_what_they_need_are_left_out() {
        let mut s = settings(&["Discogs", "gnudb", "MusicBrainz"], &[]);
        s.discogs_token = "  ".into();
        s.gnudb_email = "not an address".into();
        assert_eq!(ready(&s), vec![Source::MusicBrainz]);
        // everything off: MusicBrainz still answers
        let all_off = settings(&[], &["MusicBrainz", "gnudb", "Discogs"]);
        assert_eq!(ready(&all_off), vec![Source::MusicBrainz]);
    }

    #[test]
    fn put_first_switches_on_and_keeps_the_rest() {
        let mut s = settings(&["MusicBrainz", "gnudb", "Discogs"], &["Discogs"]);
        put_first(&mut s, Source::Discogs);
        assert_eq!(s.order, ["Discogs", "MusicBrainz", "gnudb"]);
        assert!(s.off.is_empty());
        put_first(&mut s, Source::Gnudb);
        assert_eq!(s.order, ["gnudb", "Discogs", "MusicBrainz"]);
    }
}
