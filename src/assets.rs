use crate::config::PetPack;

pub const TRAY_ICON: &[u8] = include_bytes!("../assets/icons/32x32.png");

const HANDSOME: [&[u8]; 5] = [
    include_bytes!("../assets/characters/handsome_1.png"),
    include_bytes!("../assets/characters/handsome_2.png"),
    include_bytes!("../assets/characters/handsome_3.png"),
    include_bytes!("../assets/characters/handsome_4.png"),
    include_bytes!("../assets/characters/handsome_5.png"),
];

const BEAUTIFUL: [&[u8]; 5] = [
    include_bytes!("../assets/characters/beautiful_1.png"),
    include_bytes!("../assets/characters/beautiful_2.png"),
    include_bytes!("../assets/characters/beautiful_3.png"),
    include_bytes!("../assets/characters/beautiful_4.png"),
    include_bytes!("../assets/characters/beautiful_5.png"),
];

const CATS: [&[u8]; 3] = [
    include_bytes!("../assets/characters/cats_1.png"),
    include_bytes!("../assets/characters/cats_2.png"),
    include_bytes!("../assets/characters/cats_3.png"),
];

const DOGS: [&[u8]; 3] = [
    include_bytes!("../assets/characters/dogs_1.png"),
    include_bytes!("../assets/characters/dogs_2.png"),
    include_bytes!("../assets/characters/dogs_3.png"),
];

pub fn sprite(pack: PetPack, variant: usize) -> &'static [u8] {
    let group: &[&[u8]] = match pack {
        PetPack::Handsome => &HANDSOME,
        PetPack::Beautiful => &BEAUTIFUL,
        PetPack::Cats => &CATS,
        PetPack::Dogs => &DOGS,
    };
    group[variant % group.len()]
}
