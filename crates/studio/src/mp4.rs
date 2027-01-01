//! Puts compressed pictures and sound into one MP4 file, with what a player
//! needs to know first, so that it starts before all of it has arrived. Only
//! the one shape that is made here: H.264 without pictures out of order, and
//! AAC.

/// Compressed parts in the order they are played.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    pub data: Vec<u8>,
    pub sizes: Vec<u32>,
    /// Which parts stand on their own, counted from nothing. Empty for all.
    pub keys: Vec<u32>,
    /// How a decoder is set up, as the encoder gave it.
    pub setup: Vec<u8>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Picture {
    pub width: u16,
    pub height: u16,
    pub fps: u32,
}
/// Sound comes in parts of this many samples.
const PART: u32 = 1024;
const RATE: u32 = 48_000;
/// Time is counted in these parts of a second for the film as a whole.
const SCALE: u32 = 1_000;

struct Boxes(Vec<u8>);
impl Boxes {
    fn put(&mut self, name: &[u8; 4], fill: impl FnOnce(&mut Self)) {
        let at = self.0.len();
        self.0.extend([0; 4]);
        self.0.extend(name);
        fill(self);
        let size = (self.0.len() - at) as u32;
        self.0[at..at + 4].copy_from_slice(&size.to_be_bytes());
    }
    /// One with a version and flags in front.
    fn full(&mut self, name: &[u8; 4], flags: u32, fill: impl FnOnce(&mut Self)) {
        self.put(name, |b| {
            b.u32(flags);
            fill(b)
        })
    }
    fn u8(&mut self, n: u8) {
        self.0.push(n)
    }
    fn u16(&mut self, n: u16) {
        self.0.extend(n.to_be_bytes())
    }
    fn u32(&mut self, n: u32) {
        self.0.extend(n.to_be_bytes())
    }
    fn zero(&mut self, n: usize) {
        self.0.resize(self.0.len() + n, 0)
    }
    fn matrix(&mut self) {
        for n in [0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x4000_0000] {
            self.u32(n)
        }
    }
}

/// About a second of each at a time, so a player never has to jump far.
fn groups(parts: usize, each: usize) -> Vec<std::ops::Range<usize>> {
    (0..parts)
        .step_by(each.max(1))
        .map(|a| a..(a + each.max(1)).min(parts))
        .collect()
}
fn bytes(track: &Track, range: &std::ops::Range<usize>) -> usize {
    track.sizes[range.clone()].iter().map(|s| *s as usize).sum()
}

pub fn file(picture: Picture, video: &Track, sound: Option<&Track>) -> Vec<u8> {
    let sound = sound.filter(|s| !s.sizes.is_empty());
    let shown = groups(video.sizes.len(), picture.fps as usize);
    let heard = sound.map_or(Vec::new(), |s| {
        groups(s.sizes.len(), (RATE / PART) as usize)
    });
    // Written once to learn how long it gets, and again with the right places.
    let empty = (vec![0; shown.len()], vec![0; heard.len()]);
    let head = header(picture, video, sound, (&shown, &heard), &empty).len();
    let mut at = head + 8;
    let mut places = empty;
    let mut order = Vec::new();
    for n in 0..shown.len().max(heard.len()) {
        if let Some(r) = shown.get(n) {
            places.0[n] = at as u32;
            at += bytes(video, r);
            order.push((video, r.clone()))
        }
        if let (Some(r), Some(s)) = (heard.get(n), sound) {
            places.1[n] = at as u32;
            at += bytes(s, r);
            order.push((s, r.clone()))
        }
    }
    let mut out = Boxes(header(picture, video, sound, (&shown, &heard), &places));
    out.0.reserve(at - head);
    out.put(b"mdat", |b| {
        for (track, range) in order {
            let from = bytes(track, &(0..range.start));
            let size = bytes(track, &range);
            b.0.extend(&track.data[from..from + size])
        }
    });
    out.0
}

type Ranges = [std::ops::Range<usize>];
fn header(
    picture: Picture,
    video: &Track,
    sound: Option<&Track>,
    (shown, heard): (&Ranges, &Ranges),
    places: &(Vec<u32>, Vec<u32>),
) -> Vec<u8> {
    let frames = video.sizes.len() as u32;
    let length = (u64::from(frames) * u64::from(SCALE) / u64::from(picture.fps.max(1))) as u32;
    let mut out = Boxes(Vec::new());
    out.put(b"ftyp", |b| {
        b.0.extend(b"isom");
        b.u32(0x200);
        b.0.extend(b"isomiso2avc1mp41")
    });
    out.put(b"moov", |b| {
        b.full(b"mvhd", 0, |b| {
            b.zero(8);
            b.u32(SCALE);
            b.u32(length);
            b.u32(0x10000);
            b.u16(0x100);
            b.zero(10);
            b.matrix();
            b.zero(24);
            b.u32(if sound.is_some() { 3 } else { 2 })
        });
        b.put(b"trak", |b| {
            entry(b, 1, length, Some(picture));
            b.put(b"mdia", |b| {
                // In steps of one picture, so none is ever a little late.
                media(b, picture.fps, frames, b"vide", "Pictures");
                b.put(b"minf", |b| {
                    b.full(b"vmhd", 1, |b| b.zero(8));
                    here(b);
                    b.put(b"stbl", |b| {
                        b.full(b"stsd", 0, |b| {
                            b.u32(1);
                            b.put(b"avc1", |b| {
                                b.zero(6);
                                b.u16(1);
                                b.zero(16);
                                b.u16(picture.width);
                                b.u16(picture.height);
                                b.u32(0x48_0000);
                                b.u32(0x48_0000);
                                b.zero(4);
                                b.u16(1);
                                b.zero(32);
                                b.u16(0x18);
                                b.u16(0xffff);
                                b.put(b"avcC", |b| b.0.extend(&video.setup));
                                b.put(b"colr", |b| {
                                    b.0.extend(b"nclx");
                                    b.u16(1);
                                    b.u16(1);
                                    b.u16(1);
                                    b.u8(0)
                                })
                            })
                        });
                        table(b, video, 1, shown, &places.0)
                    })
                })
            })
        });
        let Some(sound) = sound else { return };
        let parts = sound.sizes.len() as u32;
        b.put(b"trak", |b| {
            entry(b, 2, length, None);
            b.put(b"mdia", |b| {
                media(b, RATE, parts * PART, b"soun", "Sound");
                b.put(b"minf", |b| {
                    b.full(b"smhd", 0, |b| b.zero(4));
                    here(b);
                    b.put(b"stbl", |b| {
                        b.full(b"stsd", 0, |b| {
                            b.u32(1);
                            b.put(b"mp4a", |b| {
                                b.zero(6);
                                b.u16(1);
                                b.zero(8);
                                b.u16(2);
                                b.u16(16);
                                b.zero(4);
                                b.u32(RATE << 16);
                                b.full(b"esds", 0, |b| {
                                    let n = sound.setup.len() as u8;
                                    b.0.extend([3, 23 + n, 0, 2, 0]);
                                    b.0.extend([4, 15 + n, 0x40, 0x15, 0, 0, 0]);
                                    b.u32(192_000);
                                    b.u32(160_000);
                                    b.0.extend([5, n]);
                                    b.0.extend(&sound.setup);
                                    b.0.extend([6, 1, 2])
                                })
                            })
                        });
                        table(b, sound, PART, heard, &places.1)
                    })
                })
            })
        })
    });
    out.0
}
fn entry(b: &mut Boxes, id: u32, length: u32, picture: Option<Picture>) {
    b.full(b"tkhd", 3, |b| {
        b.zero(8);
        b.u32(id);
        b.zero(4);
        b.u32(length);
        b.zero(12);
        b.u16(if picture.is_some() { 0 } else { 0x100 });
        b.zero(2);
        b.matrix();
        let (w, h) = picture.map_or((0, 0), |p| (p.width, p.height));
        b.u32(u32::from(w) << 16);
        b.u32(u32::from(h) << 16)
    })
}
fn media(b: &mut Boxes, scale: u32, length: u32, kind: &[u8; 4], name: &str) {
    b.full(b"mdhd", 0, |b| {
        b.zero(8);
        b.u32(scale);
        b.u32(length);
        // No language.
        b.u16(0x55c4);
        b.u16(0)
    });
    b.full(b"hdlr", 0, |b| {
        b.zero(4);
        b.0.extend(kind);
        b.zero(12);
        b.0.extend(name.as_bytes());
        b.u8(0)
    })
}
/// Everything is in this same file.
fn here(b: &mut Boxes) {
    b.put(b"dinf", |b| {
        b.full(b"dref", 0, |b| {
            b.u32(1);
            b.full(b"url ", 1, |_| {})
        })
    })
}
fn table(b: &mut Boxes, track: &Track, step: u32, groups: &Ranges, places: &[u32]) {
    let count = track.sizes.len() as u32;
    b.full(b"stts", 0, |b| {
        b.u32(1);
        b.u32(count);
        b.u32(step)
    });
    if !track.keys.is_empty() {
        b.full(b"stss", 0, |b| {
            b.u32(track.keys.len() as u32);
            track.keys.iter().for_each(|k| b.u32(k + 1))
        })
    }
    b.full(b"stsc", 0, |b| {
        let mut runs: Vec<(u32, u32)> = Vec::new();
        for (n, r) in groups.iter().enumerate() {
            if runs.last().is_none_or(|l| l.1 != r.len() as u32) {
                runs.push((n as u32 + 1, r.len() as u32))
            }
        }
        b.u32(runs.len() as u32);
        for (first, each) in runs {
            b.u32(first);
            b.u32(each);
            b.u32(1)
        }
    });
    b.full(b"stsz", 0, |b| {
        b.u32(0);
        b.u32(count);
        track.sizes.iter().for_each(|s| b.u32(*s))
    });
    b.full(b"stco", 0, |b| {
        b.u32(places.len() as u32);
        places.iter().for_each(|p| b.u32(*p))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(parts: usize, fill: u8) -> Track {
        let sizes: Vec<u32> = (0..parts).map(|n| 10 + (n % 7) as u32).collect();
        let data = (0..sizes.iter().sum::<u32>())
            .map(|n| fill ^ n as u8)
            .collect();
        Track {
            data,
            sizes,
            keys: vec![0, 60],
            setup: vec![1, 2, 3],
        }
    }
    /// The box at a path, from the inside of its parent.
    fn find<'a>(mut data: &'a [u8], name: &[u8; 4]) -> Option<&'a [u8]> {
        while data.len() >= 8 {
            let size = u32::from_be_bytes(data[..4].try_into().unwrap()) as usize;
            if &data[4..8] == name {
                return Some(&data[8..size]);
            }
            data = &data[size..]
        }
        None
    }
    fn number(data: &[u8], at: usize) -> usize {
        u32::from_be_bytes(data[at..at + 4].try_into().unwrap()) as usize
    }

    #[test]
    fn every_part_is_found_where_the_table_says() {
        let video = track(75, 0x40);
        let sound = Track {
            keys: Vec::new(),
            ..track(118, 0x90)
        };
        let picture = Picture {
            width: 1080,
            height: 1920,
            fps: 30,
        };
        let out = file(picture, &video, Some(&sound));
        assert_eq!(&out[4..8], b"ftyp");
        let moov = find(&out, b"moov").unwrap();
        let second = &moov[find(moov, b"mvhd").unwrap().len() + 8..];
        let first = find(second, b"trak").unwrap();
        let after = &second[first.len() + 8..];
        for (trak, track) in [(first, &video), (find(after, b"trak").unwrap(), &sound)] {
            let mut stbl = find(trak, b"mdia").unwrap();
            for name in [b"minf", b"stbl"] {
                stbl = find(stbl, name).unwrap()
            }
            let places = find(stbl, b"stco").unwrap();
            let runs = find(stbl, b"stsc").unwrap();
            let each = |n: usize| {
                let count = number(runs, 4);
                (0..count)
                    .rev()
                    .map(|i| (number(runs, 8 + i * 12), number(runs, 12 + i * 12)))
                    .find(|(from, _)| *from <= n + 1)
                    .unwrap()
                    .1
            };
            let (mut part, mut from) = (0, 0);
            for n in 0..number(places, 4) {
                let mut at = number(places, 8 + n * 4);
                for _ in 0..each(n) {
                    let size = track.sizes[part] as usize;
                    assert_eq!(out[at..at + size], track.data[from..from + size]);
                    (at, from, part) = (at + size, from + size, part + 1)
                }
            }
            assert_eq!((part, from), (track.sizes.len(), track.data.len()));
        }
        // Without sound there is one track, and the pictures are all there.
        let quiet = file(picture, &video, None);
        assert!(quiet.len() < out.len() - sound.data.len());
        assert!(quiet.windows(4).filter(|w| w == b"trak").count() == 1);
    }
}
