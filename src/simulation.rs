use mod_api::{
    BlockKey, BlockState, ClientHost, Heightmap, HostBlockStates, LevelRef, LightCoords,
    ModelInstance, Overlay, PipelineQuad,
};
use std::f64::consts::TAU;
use std::ops::{Add, Mul, Sub};

const BIRDS: usize = 50;
const MOTHS: usize = 8;
const SPIDERS: usize = 16;
const UP: Vec3 = Vec3([0.0, 1.0, 0.0]);
const AXES: [Vec3; 6] = [
    Vec3([1.0, 0.0, 0.0]),
    Vec3([-1.0, 0.0, 0.0]),
    UP,
    Vec3([0.0, -1.0, 0.0]),
    Vec3([0.0, 0.0, 1.0]),
    Vec3([0.0, 0.0, -1.0]),
];

#[derive(Clone, Copy, Default)]
pub struct Vec3(pub [f64; 3]);

impl From<[f64; 3]> for Vec3 {
    fn from(value: [f64; 3]) -> Self {
        Self(value)
    }
}
impl Add for Vec3 {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self(std::array::from_fn(|i| self.0[i] + other.0[i]))
    }
}
impl Sub for Vec3 {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        self + other * -1.0
    }
}
impl Mul<f64> for Vec3 {
    type Output = Self;
    fn mul(self, value: f64) -> Self {
        Self(self.0.map(|axis| axis * value))
    }
}
impl Vec3 {
    fn cell(self) -> [i32; 3] {
        self.0.map(|axis| axis.floor() as i32)
    }
    fn center(cell: [i32; 3]) -> Self {
        Self(cell.map(|axis| f64::from(axis) + 0.5))
    }
    fn dot(self, other: Self) -> f64 {
        self.0.iter().zip(other.0).map(|(a, b)| a * b).sum()
    }
    fn cross(self, other: Self) -> Self {
        let [x, y, z] = self.0;
        let [a, b, c] = other.0;
        Self([y * c - z * b, z * a - x * c, x * b - y * a])
    }
    fn length(self) -> f64 {
        self.dot(self).sqrt()
    }
    fn normal(self) -> Self {
        self * self.length().max(1e-9).recip()
    }
    fn mix(self, next: Self, t: f64) -> Self {
        self + (next - self) * t
    }
}

struct Random(u64);

impl Default for Random {
    fn default() -> Self {
        Self(0x88d3_02bf_d09a_87ad)
    }
}
impl Random {
    fn unit(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn angle(&mut self) -> f64 {
        self.unit() * TAU
    }
    fn vector(&mut self) -> Vec3 {
        Vec3(std::array::from_fn(|_| self.unit() * 2.0 - 1.0))
    }
    fn offset(&mut self, radius: i32) -> i32 {
        (self.unit() * f64::from(2 * radius + 1)) as i32 - radius
    }
}

struct World<'a> {
    host: &'a dyn ClientHost,
    level: LevelRef,
    cobweb: BlockKey,
}

impl World<'_> {
    fn block(&self, cell: [i32; 3]) -> Option<BlockState> {
        self.level.block_state(self.host, cell)
    }

    fn open(&self, cell: [i32; 3]) -> bool {
        self.block(cell).is_some_and(|state| {
            state.block() == self.cobweb || self.host.block_collision(cell).is_empty()
        })
    }

    fn solid(&self, cell: [i32; 3]) -> bool {
        self.block(cell)
            .is_some_and(|state| self.host.block_states().is_solid_render(state) == Some(true))
    }

    fn has_roost(&self, perch: Vec3) -> bool {
        self.block((perch - UP * 0.5).cell()).is_some_and(|state| {
            self.host.block_in_tag(state.block(), "minecraft:leaves") == Some(true)
        })
    }

    fn surface(&self, x: i32, z: i32) -> Option<i32> {
        self.host
            .client_surface_heights(&[(x, z)], Heightmap::MotionBlocking)
            .ok()?
            .into_iter()
            .next()
            .flatten()
    }

    fn lamp(&self, cell: [i32; 3]) -> bool {
        self.block(cell).is_some_and(|state| {
            self.host
                .block_states()
                .light_emission(state)
                .is_some_and(|light| light > 13)
                && self
                    .level
                    .can_see_sky(self.host, [cell[0], cell[1] + 1, cell[2]])
                    == Some(true)
        })
    }
}

#[derive(Clone, Copy)]
struct Bird {
    at: Vec3,
    before: Vec3,
    velocity: Vec3,
    heading: Vec3,
    nest: Vec3,
    flight: u32,
    perch: u32,
}

impl Bird {
    fn spawn(world: &World<'_>, player: Vec3, random: &mut Random) -> Option<Self> {
        let [px, _, pz] = player.cell();
        let x = px + random.offset(56);
        let z = pz + random.offset(56);
        let y = world.surface(x, z)?;
        let leaves = [x, y - 1, z];
        let state = world.block(leaves)?;
        if world.host.block_in_tag(state.block(), "minecraft:leaves") != Some(true) {
            return None;
        }
        let biome = world.level.client_biome(world.host, leaves)?;
        if !["is_forest", "is_taiga", "is_jungle"].iter().any(|tag| {
            world
                .level
                .biome_in_tag(world.host, &biome, &format!("minecraft:{tag}"))
                == Some(true)
                || world
                    .level
                    .biome_in_tag(world.host, &biome, &format!("c:{tag}"))
                    == Some(true)
        }) {
            return None;
        }
        let at = Vec3::center([x, y, z]) - UP * 0.17;
        if (at - player).length() < 10.0 || !world.open(at.cell()) {
            return None;
        }
        let heading = random.vector().normal();
        Some(Self {
            at,
            before: at,
            velocity: Vec3::default(),
            heading,
            nest: at,
            flight: 0,
            perch: 35 + (random.unit() * 120.0) as u32,
        })
    }

    fn tick(
        &mut self,
        world: &World<'_>,
        flock: &[Self],
        disturbances: &[Vec3],
        random: &mut Random,
    ) {
        self.before = self.at;
        let scare = disturbances
            .iter()
            .map(|at| self.at - *at)
            .filter(|away| away.length() < 10.0)
            .min_by(|a, b| a.dot(*a).total_cmp(&b.dot(*b)));
        if self.perch > 0 {
            if scare.is_none() && (self.perch % 12 != 0 || world.has_roost(self.nest)) {
                self.perch -= 1;
                if self.perch > 0 {
                    return;
                }
            } else {
                self.perch = 0;
            }
            self.flight = 0;
            self.velocity = self.heading * 0.2 + UP * 0.28;
        }
        self.flight += 1;
        let mut alignment = Vec3::default();
        let mut cohesion = Vec3::default();
        let mut separation = Vec3::default();
        let mut neighbors = 0;
        for other in flock.iter().filter(|bird| bird.perch == 0) {
            let delta = other.at - self.at;
            let distance = delta.dot(delta);
            if !(1e-8..400.0).contains(&distance) {
                continue;
            }
            neighbors += 1;
            alignment = alignment + other.velocity;
            cohesion = cohesion + delta;
            if distance < 9.0 {
                separation = separation - delta.normal() * 0.028;
            }
        }
        let mut steering = separation + random.vector() * 0.023;
        if neighbors > 0 {
            let count = f64::from(neighbors);
            steering = steering
                + (alignment * count.recip() - self.velocity) * 0.06
                + cohesion * (0.003 / count);
        }
        if let Some(away) = scare {
            steering = steering + away.normal() * 0.17 + UP * 0.045;
        }
        let returning = scare.is_none() && self.flight > 165;
        if returning {
            let to_nest = self.nest - self.at;
            if to_nest.length() < 0.55 && world.has_roost(self.nest) {
                self.at = self.nest;
                self.perch = 45 + (random.unit() * 155.0) as u32;
                return;
            }
            steering = steering + to_nest.normal() * 0.13 - self.velocity * 0.16;
        } else {
            let target_y = self.nest.0[1] + 5.0 + random.unit() * 5.0;
            steering = steering + UP * ((target_y - self.at.0[1]) * 0.01).clamp(-0.06, 0.06);
        }
        let ahead = self.at + self.velocity.normal() * 1.6;
        if !world.open(ahead.cell()) {
            steering = steering + UP * 0.12
        }
        self.velocity = (self.velocity + steering) * 0.96;
        let speed = self.velocity.length();
        if speed > 1e-8 {
            self.velocity = self.velocity * (speed.clamp(0.19, 0.55) / speed);
        }
        let next = self.at + self.velocity;
        if world.open(next.cell()) {
            self.at = next;
            self.heading = self.velocity.normal();
        } else {
            self.velocity = self.velocity * -0.3 + UP * 0.24;
        }
    }
}

struct Moth {
    lamp: [i32; 3],
    at: Vec3,
    before: Vec3,
    phase: f64,
    age: u32,
    sprite: usize,
}

impl Moth {
    fn tick(&mut self, world: &World<'_>) {
        self.age += 1;
        self.before = self.at;
        self.phase += 0.083;
        let t = self.phase;
        let offset = Vec3([
            t.cos() * (0.82 + 0.19 * (2.9 * t).sin()),
            0.33 + 0.34 * (1.33 * t).sin() + 0.15 * (4.1 * t).cos(),
            t.sin() * (0.82 + 0.17 * (2.1 * t).cos()),
        ]);
        let next = Vec3::center(self.lamp) + offset;
        if world.open(next.cell()) {
            self.at = next
        }
    }
}

struct Spider {
    at: Vec3,
    before: Vec3,
    normal: Vec3,
    forward: Vec3,
    age: u32,
}

impl Spider {
    fn spawn(world: &World<'_>, web: [i32; 3], random: &mut Random) -> Option<Self> {
        let start = (random.unit() * 6.0) as usize;
        for i in 0..6 {
            let toward = AXES[(start + i) % 6];
            let center = Vec3::center(web);
            if !world.solid((center + toward).cell()) {
                continue;
            }
            let at = center + toward * 0.48;
            let normal = toward * -1.0;
            let forward = tangent(normal, random.vector());
            return Some(Self {
                at,
                before: at,
                normal,
                forward,
                age: 0,
            });
        }
        None
    }

    fn tick(&mut self, world: &World<'_>, random: &mut Random) -> bool {
        self.age += 1;
        self.before = self.at;
        self.forward = tangent(self.normal, self.forward + random.vector() * 0.15);
        let next = self.at + self.forward * 0.046;
        let support = self.at - self.normal * 0.06;
        if !world.solid(support.cell()) {
            return false;
        }
        if world.open(next.cell()) && world.solid((next - self.normal * 0.06).cell()) {
            self.at = next;
            return true;
        }
        // At an edge, follow the next exposed face of the same solid block or a
        // perpendicular wall. The small offset keeps the quad outside the surface.
        let center = Vec3::center(support.cell());
        for axis in AXES {
            if axis.dot(self.forward) < 0.55 || axis.dot(self.normal).abs() > 0.1 {
                continue;
            }
            let around = center + axis * 0.52 + self.normal * 0.46;
            if world.open(around.cell()) {
                self.at = around;
                self.before = around;
                self.forward = self.normal * -1.0;
                self.normal = axis;
                return true;
            }
            let wall = center + self.normal + axis;
            if world.solid(wall.cell()) {
                let at = wall - axis * 0.52 - self.normal * 0.46;
                if world.open(at.cell()) {
                    self.at = at;
                    self.before = at;
                    self.forward = self.normal;
                    self.normal = axis * -1.0;
                    return true;
                }
            }
        }
        self.forward = self.forward * -1.0;
        true
    }
}

fn tangent(normal: Vec3, aim: Vec3) -> Vec3 {
    let plane = aim - normal * aim.dot(normal);
    if plane.length() < 1e-6 {
        return AXES
            .into_iter()
            .find(|axis| axis.dot(normal).abs() < 0.1)
            .unwrap();
    }
    plane.normal()
}

#[derive(Default)]
pub struct Scene {
    random: Random,
    tick: u32,
    birds: Vec<Bird>,
    moths: Vec<Moth>,
    spiders: Vec<Spider>,
    disturbances: Vec<Vec3>,
    was_sleeping: bool,
    hat_man: Option<Vec3>,
}

impl Scene {
    pub fn counts(&self) -> [usize; 4] {
        [
            self.birds.len(),
            self.moths.len(),
            self.spiders.len(),
            usize::from(self.hat_man.is_some()),
        ]
    }

    pub fn tick(&mut self, host: &dyn ClientHost) {
        let Some(player) = host.local_player().map(|player| player.entity()) else {
            return;
        };
        let (Some(position), Some(level), Some(clock), Some(cobweb)) = (
            player.position(host),
            host.level(host.dimension()),
            host.clock(),
            host.block_key("minecraft:cobweb"),
        ) else {
            return;
        };
        let position = Vec3(position);
        let world = World {
            host,
            level,
            cobweb,
        };
        self.tick = self.tick.wrapping_add(1);
        let overworld = host.dimension() == "minecraft:overworld";
        let day = clock.day_time.rem_euclid(24_000) < 13_000;
        let bed = host
            .living(player)
            .and_then(|living| living.sleeping_pos(host));
        self.tick_hat_man(&world, bed, clock.day_time);
        if host.setting_bool("birds").unwrap_or(true) && overworld && day {
            self.birds
                .retain(|bird| (bird.at - position).length() < 128.0 && bird.flight < 900);
            let mut disturbances = vec![position];
            if self.tick.is_multiple_of(10) && !self.birds.is_empty() {
                let extent = Vec3([70.0, 36.0, 70.0]);
                self.disturbances = level
                    .entities_in(host, (position - extent).0, (position + extent).0)
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|entity| *entity != player)
                    .take(128)
                    .filter_map(|entity| entity.position(host).map(Vec3))
                    .collect();
            }
            disturbances.extend_from_slice(&self.disturbances);
            let flock = self.birds.clone();
            for bird in &mut self.birds {
                bird.tick(&world, &flock, &disturbances, &mut self.random);
            }
            let rain = level.weather(host).is_some_and(|(rain, _)| rain > 0.2);
            if self.birds.len() < BIRDS
                && (!rain || self.random.unit() < 0.01)
                && let Some(bird) = Bird::spawn(&world, position, &mut self.random)
                && self
                    .birds
                    .iter()
                    .all(|other| (other.nest - bird.nest).length() > 2.0)
            {
                self.birds.push(bird);
            }
        } else {
            self.birds.clear();
            self.disturbances.clear();
        }
        if host.setting_bool("moths").unwrap_or(true) && overworld && !day {
            self.tick_moths(&world, position);
        } else {
            self.moths.clear();
        }
        if host.setting_bool("spiders").unwrap_or(true) {
            self.tick_spiders(&world, position);
        } else {
            self.spiders.clear();
        }
    }

    fn tick_moths(&mut self, world: &World<'_>, player: Vec3) {
        let tick = self.tick;
        self.moths.retain_mut(|moth| {
            if moth.age >= 500
                || (moth.at - player).length() > 32.0
                || (tick.is_multiple_of(20) && !world.lamp(moth.lamp))
            {
                return false;
            }
            moth.tick(world);
            true
        });
        if self.moths.len() >= MOTHS {
            return;
        }
        let [x, y, z] = player.cell();
        for _ in 0..24 {
            let r = &mut self.random;
            let lamp = [x + r.offset(10), y + r.offset(4), z + r.offset(10)];
            if self.moths.iter().filter(|moth| moth.lamp == lamp).count() >= 4 || !world.lamp(lamp)
            {
                continue;
            }
            let at = Vec3::center(lamp) + UP * 0.7;
            if world.open(at.cell()) {
                self.moths.push(Moth {
                    lamp,
                    at,
                    before: at,
                    phase: r.angle(),
                    age: 0,
                    sprite: (r.unit() * 2.0) as usize,
                });
                break;
            }
        }
    }

    fn tick_spiders(&mut self, world: &World<'_>, player: Vec3) {
        self.spiders.retain_mut(|spider| {
            spider.age < 500
                && (spider.at - player).length() < 32.0
                && spider.tick(world, &mut self.random)
        });
        if self.spiders.len() >= SPIDERS {
            return;
        }
        let [x, y, z] = player.cell();
        for _ in 0..24 {
            let r = &mut self.random;
            let web = [x + r.offset(10), y + r.offset(5), z + r.offset(10)];
            if (Vec3::center(web) - player).length() < 2.0
                || !world
                    .block(web)
                    .is_some_and(|state| state.block() == world.cobweb)
            {
                continue;
            }
            if let Some(spider) = Spider::spawn(world, web, r)
                && self
                    .spiders
                    .iter()
                    .all(|other| (other.at - spider.at).length() > 0.55)
            {
                self.spiders.push(spider);
                break;
            }
        }
    }

    fn tick_hat_man(&mut self, world: &World<'_>, bed: Option<[i32; 3]>, day_time: i64) {
        let sleeping = bed.is_some();
        if !sleeping || !world.host.setting_bool("hat_man").unwrap_or(false) {
            self.hat_man = None;
        } else if !self.was_sleeping
            && day_time.div_euclid(24_000).rem_euclid(8) == 4
            && self.random.unit() < 0.5
            && let Some([x, y, z]) = bed
        {
            let facing = world
                .block([x, y, z])
                .and_then(|state| world.host.block_state_string(state));
            if let Some(bed) = facing {
                let escape = if bed.contains("facing=north") {
                    [0, 2]
                } else if bed.contains("facing=south") {
                    [0, -2]
                } else if bed.contains("facing=east") {
                    [-2, 0]
                } else {
                    [2, 0]
                };
                let at = Vec3::center([x + escape[0], y, z + escape[1]]);
                if world.open(at.cell()) {
                    self.hat_man = Some(at + UP * 0.45)
                }
            }
        }
        self.was_sleeping = sleeping;
    }

    pub fn draw(
        &self,
        camera: Vec3,
        right: Vec3,
        up: Vec3,
        partial: f64,
        birds: &mut [Vec<ModelInstance>; super::BIRD_SPRITES.len()],
        batches: &mut [Vec<PipelineQuad>; super::SPRITES.len()],
    ) {
        // Baked model instances enter the shader pack's geometry buffers, including its depth
        // and material outputs. The model is a single south face centred in the unit cube.
        let right_axis = right * 1.06;
        let up_axis = up * 1.06;
        let normal = right.cross(up);
        let offset = (right_axis + up_axis + normal) * -0.5;
        let transform = std::array::from_fn(|index| {
            [right_axis, up_axis, normal, offset][index % 4].0[index / 4] as f32
        });
        for bird in &self.birds {
            let at = bird.before.mix(bird.at, partial);
            if (at - camera).length() < 0.7 {
                continue;
            }
            let direction = usize::from(bird.heading.dot(right) >= 0.0);
            let frame = if bird.perch > 0 {
                direction
                    + if (self.tick / 22).is_multiple_of(5) {
                        2
                    } else {
                        0
                    }
            } else {
                4 + 2 * direction + (self.tick as usize / 2 + bird.flight as usize % 2) % 2
            };
            birds[frame].push(ModelInstance::new(
                at.0,
                transform,
                0xffff_ffff,
                LightCoords::FULL_BRIGHT,
                Overlay::NONE,
            ));
        }
        for moth in &self.moths {
            let at = moth.before.mix(moth.at, partial);
            let forward = (moth.at - moth.before).normal();
            let side = tangent(forward, UP).cross(forward).normal();
            let wing_up = tangent(forward, UP);
            let flap = (f64::from(moth.age) + partial)
                .mul_add(1.5, moth.phase)
                .sin()
                * 1.06;
            let forward = if forward.length() < 0.1 {
                right
            } else {
                forward
            };
            let side = if side.length() < 0.1 {
                forward.cross(up).normal()
            } else {
                side
            };
            for sign in [-1.0, 1.0] {
                let wing = side * (0.058 * flap.cos() * sign) + wing_up * (0.058 * flap.sin());
                batches[moth.sprite].push(quad(at + wing, forward * 0.082, wing, 0xffe0_d4ba));
            }
        }
        for spider in &self.spiders {
            let at = spider.before.mix(spider.at, partial);
            let across = spider.forward.cross(spider.normal).normal();
            batches[2 + (spider.age as usize / 2) % 2].push(quad(
                at,
                across * 0.102,
                spider.forward * 0.102,
                0xffb5_b5b5,
            ));
        }
        if let Some(at) = self.hat_man {
            batches[4].push(quad(at, tangent(UP, right) * 0.86, UP, 0xe6ff_ffff));
        }
    }
}

fn quad(at: Vec3, right: Vec3, up: Vec3, color: u32) -> PipelineQuad {
    PipelineQuad::spanning(
        [
            (at - right + up).0,
            (at - right - up).0,
            (at + right - up).0,
            (at + right + up).0,
        ],
        color,
    )
}
