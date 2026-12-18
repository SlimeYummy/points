mod input;

use chrono::Local;
use critical_point_core::consts::{DEFAULT_CAMERA_DIR_3D, FPS};
use critical_point_core::engine::LogicEngine;
use critical_point_core::input::InputPlayerInputs;
use critical_point_core::logic::{StateCharacterUpdate, StateSet};
use critical_point_core::parameter::ParamGame;
use critical_point_core::utils::{Castable, NumID};
use glam::{Vec2, Vec3A};
use input::{CharacterType, InputHandler};
use jolt_physics_rs::debug::{CameraState, DebugApp, DebugKeyboard, DebugMouse, run_debug_application};
use std::fs::{self, OpenOptions};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use structopt::StructOpt;

const F_FPS: f32 = FPS as f32;
const FRAC_FPS: f32 = 1.0 / F_FPS;

const PLAYER_ID: NumID = NumID::MIN_PLAYER;

#[derive(StructOpt, Debug)]
#[structopt(name = "testbed")]
struct Opt {
    #[structopt(short, long)]
    template: PathBuf,
    #[structopt(short, long)]
    asset: PathBuf,
    #[structopt(short, long)]
    save: Option<PathBuf>,
    #[structopt(short, long, default_value = "./param.json")]
    param: PathBuf,
}

struct Testbed {
    state_set: Arc<StateSet>,
    input_handler: InputHandler,
    logic_frame: u32,
    current_secs: f32,
    view_rads: Vec2,
    engine: Box<LogicEngine>,
}

impl Testbed {
    fn new(opt: &Opt, param: ParamGame) -> Testbed {
        let mut engine = Box::new(LogicEngine::new().unwrap());
        let save_path = match &opt.save {
            Some(p) => Some(p.join(format!("save_{}", Local::now().format("%Y%m%d_%H%M%S")))),
            None => None,
        };
        let state_set = engine.start_game(param, save_path).unwrap();
        Testbed {
            engine,
            state_set,
            input_handler: InputHandler::new(CharacterType::Melee),
            logic_frame: 0,
            current_secs: 0.0,
            view_rads: Vec2::ZERO,
        }
    }
}

impl DebugApp for Testbed {
    fn cpp_physics_system(&mut self) -> *mut u8 {
        unsafe { self.engine.phy_system().unwrap().cpp_physics_system() }
    }

    fn update_frame(
        &mut self,
        delta: f32,
        _camera: &CameraState,
        mouse: &mut DebugMouse,
        keyboard: &mut DebugKeyboard,
    ) -> bool {
        self.input_handler.handle(mouse, keyboard, self.view_rads);

        self.current_secs += delta;
        let next_secs = ((self.logic_frame + 1) as f32) / F_FPS;
        // let next_secs = (self.logic_frame + 1) as f32;
        if (next_secs - self.current_secs).abs() >= 0.5 * FRAC_FPS {
            return true;
        }

        self.logic_frame += 1;
        let events = self.input_handler.take_events();
        self.state_set = self
            .engine
            .update_game(vec![InputPlayerInputs::new(PLAYER_ID, self.logic_frame, events)])
            .unwrap();
        true
    }

    fn get_initial_camera(&mut self, state: &mut CameraState) {
        state.pos = Vec3A::ZERO;
        state.forward = (3.0 * DEFAULT_CAMERA_DIR_3D + Vec3A::new(0.0, -2.0, 0.0)).normalize();
    }

    fn get_camera_pivot(&mut self, heading: f32, pitch: f32) -> Vec3A {
        self.view_rads = Vec2::new(-heading, pitch);

        if self.state_set.chara_updates.len() == 0 {
            return Vec3A::ZERO;
        }

        let player = self
            .state_set
            .chara_updates
            .iter()
            .find(|x| x.id == PLAYER_ID)
            .unwrap()
            .as_ref()
            .cast::<StateCharacterUpdate>()
            .unwrap();

        let fwd = Vec3A::new(pitch.cos() * heading.cos(), pitch.sin(), pitch.cos() * heading.sin());
        let pos = player.physics.position;
        Vec3A::new(pos.x, pos.y + 1.0, pos.z) - 3.0 * fwd
    }
}

fn main() {
    fern::Dispatch::new()
        .format(|out, message, record| {
            out.finish(format_args!(
                "[{} {}] {}",
                Local::now().format("%y-%m-%d %H:%M:%S%.3f"),
                record.level(),
                message
            ))
        })
        .chain(
            fern::Dispatch::new()
                .level(log::LevelFilter::Warn)
                .level_for("critical_point_core", log::LevelFilter::Debug)
                .level_for("critical_point_demo", log::LevelFilter::Debug)
                .filter(|md| !md.target().starts_with('#'))
                .chain(std::io::stdout())
                .chain(
                    OpenOptions::new()
                    .write(true)
                    .create(true)
                    .truncate(true)
                    .open("../../test-tmp/demo.log")
                    .unwrap()
                ),
        )
        .chain(
            fern::Dispatch::new().filter(|md| md.target().starts_with('#')).chain(
                OpenOptions::new()
                    .write(true)
                    .create(true)
                    .truncate(true)
                    .open("../../test-tmp/demo_anim.log")
                    .unwrap(),
            ),
        )
        .apply()
        .unwrap();

    std::env::set_current_dir("/project/points/critical-point/demo").unwrap();

    // let opt = Opt::from_args();
    let opt = Opt {
        template: PathBuf::from("/project/points/test-tmp/demo-template"),
        asset: PathBuf::from("/project/points/test-tmp/test-asset"),
        save: None,
        param: PathBuf::from("./param.json"),
    };
    if !opt.template.is_dir() {
        panic!("template not found: {:?}", opt.template);
    }
    if !opt.asset.is_dir() {
        panic!("asset not found: {:?}", opt.asset);
    }
    LogicEngine::initialize(&opt.template, &opt.asset).unwrap();

    let buf = fs::read_to_string(&opt.param).unwrap();
    let param = serde_json::from_str(&buf).unwrap();

    let testbed = Arc::new(Mutex::new(Testbed::new(&opt, param)));
    run_debug_application(testbed.clone());
    println!(">>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>> x");
}
