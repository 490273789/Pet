use std::time::{Duration, Instant};

use rand::{Rng, SeedableRng, rngs::SmallRng};

use crate::{config::PetPack, display::WorkRect};

pub const PET_WINDOW_WIDTH: f32 = 128.0;
pub const PET_WINDOW_HEIGHT: f32 = 152.0;
pub const SPRITE_SIZE: f32 = 96.0;
const UPDATE_HZ: f32 = 30.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Moving,
    Idle,
}

#[derive(Debug, Clone)]
pub struct Pet {
    pub variant: usize,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub facing_left: bool,
    pub motion: Motion,
    pub frame: usize,
    pub call_until: Option<Instant>,
    behavior_until: Instant,
}

impl Pet {
    pub fn is_calling(&self, now: Instant) -> bool {
        self.call_until.is_some_and(|deadline| deadline > now)
    }
}

#[derive(Debug)]
pub struct PetWorld {
    pub pack: PetPack,
    pub pets: Vec<Pet>,
    rng: SmallRng,
    last_update: Instant,
    animation_accumulator: f32,
}

impl PetWorld {
    pub fn new(pack: PetPack, area: WorkRect) -> Self {
        Self::with_seed(pack, area, rand::random())
    }

    pub fn with_seed(pack: PetPack, area: WorkRect, seed: u64) -> Self {
        let mut rng = SmallRng::seed_from_u64(seed);
        let now = Instant::now();
        let logical_width = area.width as f32;
        let logical_height = area.height as f32;
        let mut pets = Vec::with_capacity(pack.count());

        for id in 0..pack.count() {
            let column = id as f32 / pack.count().max(1) as f32;
            let x =
                (logical_width * column + 20.0).min((logical_width - PET_WINDOW_WIDTH).max(0.0));
            let max_y = (logical_height - PET_WINDOW_HEIGHT).max(0.0);
            let y = if max_y > 0.0 {
                rng.random_range(0.0..=max_y)
            } else {
                0.0
            };
            let speed = rng.random_range(18.0..38.0);
            let angle = rng.random_range(-0.45f32..=0.45);
            pets.push(Pet {
                variant: id,
                x,
                y,
                vx: speed * angle.cos(),
                vy: speed * angle.sin(),
                facing_left: false,
                motion: Motion::Moving,
                frame: id % 8,
                call_until: None,
                behavior_until: now + Duration::from_secs(rng.random_range(2..6)),
            });
        }

        Self {
            pack,
            pets,
            rng,
            last_update: now,
            animation_accumulator: 0.0,
        }
    }

    /// Advances movement at 30 Hz and reports whether the 12 fps sprite frame changed.
    ///
    /// `None` means the fixed update interval has not elapsed yet. Callers can move
    /// native windows after every `Some` result, but only need to redraw on `Some(true)`.
    pub fn update(&mut self, now: Instant, area: WorkRect, scale_factor: f64) -> Option<bool> {
        let elapsed = now
            .saturating_duration_since(self.last_update)
            .as_secs_f32()
            .min(0.25);
        if elapsed < 1.0 / UPDATE_HZ {
            return None;
        }
        self.last_update = now;
        self.animation_accumulator += elapsed;
        let animate = self.animation_accumulator >= 1.0 / 12.0;
        if animate {
            self.animation_accumulator %= 1.0 / 12.0;
        }

        let logical_width = area.width as f32 / scale_factor as f32;
        let logical_height = area.height as f32 / scale_factor as f32;
        let max_x = (logical_width - PET_WINDOW_WIDTH).max(0.0);
        let max_y = (logical_height - PET_WINDOW_HEIGHT).max(0.0);

        for pet in &mut self.pets {
            if pet.call_until.is_some_and(|deadline| deadline <= now) {
                pet.call_until = None;
            }

            if now >= pet.behavior_until && !pet.is_calling(now) {
                if self.rng.random_bool(0.24) {
                    pet.motion = Motion::Idle;
                    pet.vx = 0.0;
                    pet.vy = 0.0;
                    pet.behavior_until =
                        now + Duration::from_millis(self.rng.random_range(700..1800));
                } else {
                    pet.motion = Motion::Moving;
                    let speed = self.rng.random_range(18.0..42.0);
                    let angle = self.rng.random_range(-0.8f32..=0.8);
                    let direction = if self.rng.random_bool(0.5) { -1.0 } else { 1.0 };
                    pet.vx = direction * speed * angle.cos().abs();
                    pet.vy = speed * angle.sin() * 0.45;
                    pet.facing_left = pet.vx < 0.0;
                    pet.behavior_until = now + Duration::from_secs(self.rng.random_range(2..7));
                }
            }

            if pet.motion == Motion::Moving && !pet.is_calling(now) {
                pet.x += pet.vx * elapsed;
                pet.y += pet.vy * elapsed;
            }

            if pet.x <= 0.0 {
                pet.x = 0.0;
                pet.vx = pet.vx.abs();
                pet.facing_left = false;
            } else if pet.x >= max_x {
                pet.x = max_x;
                pet.vx = -pet.vx.abs();
                pet.facing_left = true;
            }
            if pet.y <= 0.0 {
                pet.y = 0.0;
                pet.vy = pet.vy.abs();
            } else if pet.y >= max_y {
                pet.y = max_y;
                pet.vy = -pet.vy.abs();
            }

            if animate {
                pet.frame = if pet.is_calling(now) {
                    10 + ((pet.frame + 1) % 2)
                } else if pet.motion == Motion::Idle {
                    8 + ((pet.frame + 1) % 2)
                } else {
                    (pet.frame + 1) % 8
                };
            }
        }

        self.apply_avoidance(max_x, max_y);
        Some(animate)
    }

    fn apply_avoidance(&mut self, max_x: f32, max_y: f32) {
        const MIN_DISTANCE: f32 = 54.0;
        for left in 0..self.pets.len() {
            for right in (left + 1)..self.pets.len() {
                let dx = self.pets[right].x - self.pets[left].x;
                let dy = self.pets[right].y - self.pets[left].y;
                let distance_squared = dx * dx + dy * dy;
                if distance_squared > 0.01 && distance_squared < MIN_DISTANCE * MIN_DISTANCE {
                    let distance = distance_squared.sqrt();
                    let push = (MIN_DISTANCE - distance) * 0.06;
                    let nx = dx / distance;
                    let ny = dy / distance;
                    self.pets[left].x = (self.pets[left].x - nx * push).clamp(0.0, max_x);
                    self.pets[left].y = (self.pets[left].y - ny * push).clamp(0.0, max_y);
                    self.pets[right].x = (self.pets[right].x + nx * push).clamp(0.0, max_x);
                    self.pets[right].y = (self.pets[right].y + ny * push).clamp(0.0, max_y);
                }
            }
        }
    }

    pub fn call_all(&mut self, now: Instant) -> usize {
        for pet in &mut self.pets {
            pet.call_until = Some(now + Duration::from_millis(2500));
            pet.frame = 10;
        }
        self.pets.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(width: u32, height: u32) -> WorkRect {
        WorkRect {
            x: 0,
            y: 0,
            width,
            height,
        }
    }

    #[test]
    fn pack_counts_are_correct() {
        assert_eq!(
            PetWorld::with_seed(PetPack::Handsome, area(640, 260), 1)
                .pets
                .len(),
            5
        );
        assert_eq!(
            PetWorld::with_seed(PetPack::Beautiful, area(640, 260), 1)
                .pets
                .len(),
            5
        );
        assert_eq!(
            PetWorld::with_seed(PetPack::Cats, area(640, 260), 1)
                .pets
                .len(),
            3
        );
        assert_eq!(
            PetWorld::with_seed(PetPack::Dogs, area(640, 260), 1)
                .pets
                .len(),
            3
        );
    }

    #[test]
    fn movement_stays_inside_activity_area() {
        let mut world = PetWorld::with_seed(PetPack::Handsome, area(640, 260), 42);
        let mut now = Instant::now();
        for _ in 0..20_000 {
            now += Duration::from_millis(34);
            world.update(now, area(640, 260), 1.0);
            for pet in &world.pets {
                assert!((0.0..=512.0).contains(&pet.x));
                assert!((0.0..=108.0).contains(&pet.y));
            }
        }
    }

    #[test]
    fn call_triggers_every_pet_and_restarts_the_deadline() {
        let mut world = PetWorld::with_seed(PetPack::Cats, area(640, 260), 2);
        let now = Instant::now();
        assert_eq!(world.call_all(now), 3);
        assert!(world.pets.iter().all(|pet| pet.is_calling(now)));

        let restarted = now + Duration::from_secs(2);
        world.call_all(restarted);
        assert!(
            world
                .pets
                .iter()
                .all(|pet| pet.is_calling(now + Duration::from_secs(3)))
        );
    }
}
