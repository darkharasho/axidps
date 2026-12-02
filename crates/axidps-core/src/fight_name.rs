//! A name for a WvW fight from where it happened: the map's short name and the objective nearest
//! the fight (`EBG: Stonemist Castle`), as AxiBridge names its logs. The objectives sit in map
//! pixels on GW2EI's replay canvas (largest side 750 px), from `/v2/wvw/objectives`.

/// Map id -> short name, world rect (min x, min y, max x, max y, in game units), canvas size
/// and objectives.
struct Map {
    id: u32,
    name: &'static str,
    rect: [f32; 4],
    canvas: [f32; 2],
    marks: &'static [(&'static str, u16, u16)],
}

const MAPS: &[Map] = &[
    Map { id: 38, name: "EBG", rect: [-35914.0, -34614.0, 37814.0, 39114.0], canvas: [716.0, 750.0], marks: EBG },
    Map { id: 95, name: "Green BL", rect: [-30720.0, -43008.0, 30720.0, 43008.0], canvas: [523.0, 750.0], marks: GREEN },
    Map { id: 96, name: "Blue BL", rect: [-30720.0, -43008.0, 30720.0, 43008.0], canvas: [523.0, 750.0], marks: BLUE },
    // The Seared Borderlands: the Alpine layout and rect; green and blue keep the Alpine names.
    Map { id: 1651, name: "Green BL", rect: [-30720.0, -43008.0, 30720.0, 43008.0], canvas: [523.0, 750.0], marks: GREEN },
    Map { id: 1654, name: "Blue BL", rect: [-30720.0, -43008.0, 30720.0, 43008.0], canvas: [523.0, 750.0], marks: BLUE },
    Map { id: 1652, name: "Red BL", rect: [-30720.0, -43008.0, 30720.0, 43008.0], canvas: [523.0, 750.0], marks: SEARED_RED },
    Map { id: 1099, name: "Red BL", rect: [-36864.0, -36864.0, 36864.0, 36864.0], canvas: [750.0, 750.0], marks: RED },
    Map { id: 968, name: "EotM", rect: [-36864.0, -36864.0, 36864.0, 36864.0], canvas: [731.0, 750.0], marks: EOTM },
    Map { id: 899, name: "OS", rect: [17064.0, 26016.0, 27624.0, 35016.0], canvas: [750.0, 639.0], marks: &[] },
];

/// Whether `map` is a WvW map (one with objectives).
pub fn is_wvw_map(map: u32) -> bool {
    MAPS.iter().any(|m| m.id == map)
}

/// The fight's name on `map` with its players around `pos` (game x, y), or `None` off WvW.
pub fn name(map: u32, pos: Option<[f32; 2]>) -> Option<String> {
    let m = MAPS.iter().find(|m| m.id == map)?;
    let Some([x, y]) = pos else {
        return Some(m.name.to_owned());
    };
    let [x0, y0, x1, y1] = m.rect;
    let px = (x - x0) / (x1 - x0) * m.canvas[0];
    // World y grows north, the canvas's down.
    let py = (1.0 - (y - y0) / (y1 - y0)) * m.canvas[1];
    let near = m.marks.iter().min_by(|a, b| {
        let d = |&(_, mx, my): &(&str, u16, u16)| (f32::from(mx) - px).hypot(f32::from(my) - py);
        d(a).total_cmp(&d(b))
    });
    Some(match near {
        Some((n, _, _)) => format!("{}: {n}", m.name),
        None => m.name.to_owned(),
    })
}

/// The median of `points` per axis (a fight's centre that a run across the map doesn't drag).
pub fn median(points: &mut [[f32; 2]]) -> Option<[f32; 2]> {
    if points.is_empty() {
        return None;
    }
    let mid = points.len() / 2;
    let mut xs: Vec<f32> = points.iter().map(|p| p[0]).collect();
    let mut ys: Vec<f32> = points.iter().map(|p| p[1]).collect();
    xs.sort_by(f32::total_cmp);
    ys.sort_by(f32::total_cmp);
    Some([xs[mid], ys[mid]])
}

const EBG: &[(&str, u16, u16)] = &[
    ("Stonemist Castle", 370, 435),
    ("Overlook", 400, 230),
    ("Lowlands", 151, 569),
    ("Valley", 592, 567),
    ("Mendon's Gap", 290, 175),
    ("Veloka Slope", 470, 200),
    ("Speldan Clearcut", 206, 200),
    ("Wildcreek Run", 221, 446),
    ("Aldon's Ledge", 106, 487),
    ("Klovan Gully", 283, 557),
    ("Jerrifer's Slough", 198, 636),
    ("Quentin Lake", 441, 592),
    ("Langor Gulch", 581, 657),
    ("Bravost Escarpment", 635, 487),
    ("Durios Gulch", 512, 445),
    ("Ogrewatch Cut", 468, 307),
    ("Anzalias Pass", 287, 314),
    ("Pangloss Rise", 541, 229),
    ("Danelon Passage", 485, 673),
    ("Golanta Clearing", 290, 644),
    ("Umberglade Woods", 595, 402),
    ("Rogue's Quarry", 143, 397),
];
const GREEN: &[(&str, u16, u16)] = &[
    ("Dreadfall Bay", 48, 435),
    ("Shadaran Hills", 501, 419),
    ("Garrison", 257, 325),
    ("Bluebriar", 182, 515),
    ("Sunnyhill", 132, 251),
    ("Redlake", 364, 530),
    ("Cragtop", 385, 241),
    ("Titanpaw", 262, 73),
    ("Bluevale Refuge", 95, 540),
    ("Faithleap", 85, 276),
    ("Foghaven", 455, 270),
    ("Hero's Lodge", 263, 660),
    ("Redwater Lowlands", 453, 549),
    ("Temple of the Fallen", 259, 515),
    ("Cohen's Overlook", 312, 393),
    ("Gertzz's Estate", 217, 382),
    ("Patrick's Ascent", 320, 468),
    ("Norfolk's Hollow", 197, 460),
];
/// Seared Red: the desert's names in the Alpine places.
const SEARED_RED: &[(&str, u16, u16)] = &[
    ("Blistering Undercroft", 48, 435),
    ("Osprey's Palace", 501, 419),
    ("Stoic Rampart", 257, 325),
    ("Parched Outpost", 182, 515),
    ("O'del Academy", 132, 251),
    ("Crankshaft Depot", 364, 530),
    ("Eternal Necropolis", 385, 241),
    ("Hamm's Lab", 262, 73),
    ("McLain's Encampment", 95, 540),
    ("Boettiger's Hideaway", 85, 276),
    ("Roy's Refuge", 455, 270),
    ("Dustwhisper Well", 263, 660),
    ("Bauer Farmstead", 453, 549),
    ("Tilly's Encampment", 259, 515),
    ("Zak's Overlook", 312, 393),
    ("Bearce's Dwelling", 217, 382),
    ("Higgins's Ascent", 320, 468),
    ("Darra's Maze", 197, 460),
];
const BLUE: &[(&str, u16, u16)] = &[
    ("Ascension Bay", 48, 435),
    ("Askalion Hills", 501, 419),
    ("Garrison", 257, 325),
    ("Redbriar", 182, 515),
    ("Woodhaven", 132, 251),
    ("Greenlake", 364, 530),
    ("Dawn's Eyrie", 385, 241),
    ("Spiritholme", 262, 73),
    ("Redvale Refuge", 95, 540),
    ("Godslore", 85, 276),
    ("Stargrove", 455, 270),
    ("Champion's Demesne", 263, 660),
    ("Greenwater Lowlands", 453, 549),
    ("Temple of Lost Prayers", 259, 515),
    ("Orchard Overlook", 312, 393),
    ("Bauer's Estate", 217, 382),
    ("Carver's Ascent", 320, 468),
    ("Battle's Hollow", 197, 460),
];
const RED: &[(&str, u16, u16)] = &[
    ("Blistering Undercroft", 28, 409),
    ("Stoic Rampart", 370, 272),
    ("Osprey's Palace", 700, 427),
    ("O'del Academy", 151, 134),
    ("Eternal Necropolis", 590, 155),
    ("Crankshaft Depot", 485, 610),
    ("Parched Outpost", 251, 579),
    ("Hamm's Lab", 367, 130),
    ("Bauer Farmstead", 654, 569),
    ("McLain's Encampment", 90, 576),
    ("Roy's Refuge", 704, 259),
    ("Boettiger's Hideaway", 23, 256),
    ("Dustwhisper Well", 376, 707),
    ("Higgins's Ascent", 415, 547),
    ("Bearce's Dwelling", 301, 440),
    ("Zak's Overlook", 433, 444),
    ("Darra's Maze", 289, 513),
    ("Tilly's Encampment", 369, 365),
];
const EOTM: &[(&str, u16, u16)] = &[
    ("Arid Fortress", 189, 481),
    ("Overgrown Fane", 361, 60),
    ("Thunder Hollow", 542, 481),
    ("Inferno's Needle", 365, 445),
    ("Stonegaze Spire", 304, 340),
    ("Tytone Perch", 426, 343),
    ("Airport", 267, 473),
    ("Altar", 269, 190),
    ("Bell Tower", 500, 452),
    ("Forge", 514, 568),
    ("Observatory", 508, 143),
    ("Shrine", 668, 417),
    ("Statuary", 372, 231),
    ("Workshop", 204, 558),
    ("Wurm Tunnel", 175, 424),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_by_nearest_objective() {
        // The middle of EBG is Stonemist Castle.
        let mid = [(-35914.0 + 37814.0) / 2.0, (-34614.0 + 39114.0) / 2.0];
        assert_eq!(name(38, Some(mid)).as_deref(), Some("EBG: Stonemist Castle"));
        assert_eq!(name(38, None).as_deref(), Some("EBG"));
        assert_eq!(name(899, Some([20000.0, 30000.0])).as_deref(), Some("OS"));
        assert_eq!(name(1, Some([0.0, 0.0])), None);
        // Blue BL's Garrison is near the middle, a little north.
        assert_eq!(name(96, Some([0.0, 5000.0])).as_deref(), Some("Blue BL: Garrison"));
        // The Seared Borderlands, by the same layout.
        assert_eq!(name(1654, Some([0.0, 5000.0])).as_deref(), Some("Blue BL: Garrison"));
        assert_eq!(name(1651, Some([0.0, 5000.0])).as_deref(), Some("Green BL: Garrison"));
        assert_eq!(name(1652, Some([0.0, 5000.0])).as_deref(), Some("Red BL: Stoic Rampart"));
    }

    #[test]
    fn median_per_axis() {
        assert_eq!(median(&mut []), None);
        assert_eq!(median(&mut [[0.0, 9.0], [5.0, 1.0], [1.0, 2.0]]), Some([1.0, 2.0]));
    }
}
