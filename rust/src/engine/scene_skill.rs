//! The skills of an actor: `src/scene_skill.cpp`.

use super::game::Game;
use super::input::Button;
use super::scene::{self, ActorChoice, SceneKind, SceneRequest};
use super::scene_actortarget::TargetFor;
use super::scene_menu::{MENU_HEIGHT, MENU_WIDTH};
use super::scene_state::Scene;
use super::scene_teleport::{TeleportBy, TeleportUser};
use super::system::{self, Sfx};
use super::transition::{self, Type};
use super::view::window::Window;
use super::view::window_help::WindowHelp;
use super::view::window_skill::WindowSkill;
use super::view::window_skillstatus::WindowSkillStatus;
use super::{algo, party, player};
use crate::lcf::Skill;

const HELP_HEIGHT: i32 = 32;
const STATUS_HEIGHT: i32 = 32;

pub struct SceneSkill {
    choice: ActorChoice,
    help: WindowHelp,
    status: WindowSkillStatus,
    skills: WindowSkill,
}

impl SceneSkill {
    pub fn start(game: &mut Game, choice: ActorChoice) -> Self {
        let (x, y) = game.env.menu_offset;
        let actor_id = choice.actor_id();
        let help = WindowHelp::new(game, x, y, MENU_WIDTH, HELP_HEIGHT);
        let status_y = y + HELP_HEIGHT;
        let status = WindowSkillStatus::new(game, x, status_y, MENU_WIDTH, STATUS_HEIGHT, actor_id);
        let skills_y = status_y + STATUS_HEIGHT;
        let height = MENU_HEIGHT - HELP_HEIGHT - STATUS_HEIGHT;
        let skills = WindowSkill::new(game, x, skills_y, MENU_WIDTH, height, actor_id);
        let mut scene = Self {
            choice,
            help,
            status,
            skills,
        };
        scene.skills.list.set_index(&mut scene.skills.window, 0);
        scene.skills.list.request_help(&scene.skills.window);
        scene.skills.update_help(game, &mut scene.help);
        scene
    }

    fn decide(&mut self, game: &mut Game) {
        let actor_id = self.choice.actor_id();
        let db = game.env.db.clone();
        let skill = self.skills.skill(game).map(|skill| skill.id);
        let skill = skill
            .filter(|skill_id| self.skills.is_enabled(game, *skill_id))
            .and_then(|skill_id| crate::lcf::element(&db.skills, skill_id));
        let Some(skill) = skill else {
            system::se_play_system(game, Sfx::Buzzer);
            return;
        };
        if skill.r#type == Skill::TYPE_SWITCH {
            system::se_play(game, &skill.sound_effect, false);
            party::use_skill(game, skill.id, actor_id, Some(actor_id));
            scene::pop_until(game, SceneKind::Map);
            game.map.set_need_refresh(true);
        } else if algo::is_normal_or_subskill(skill) {
            system::se_play_system(game, Sfx::Decision);
            let what = TargetFor::Skill {
                skill_id: skill.id,
                // A place in the party, also for an actor that a command has named
                actor_index: self.choice.index,
            };
            scene::push(game, SceneRequest::ActorTarget(what));
        } else if skill.r#type == Skill::TYPE_TELEPORT {
            system::se_play_system(game, Sfx::Decision);
            let by = TeleportBy {
                skill_id: skill.id,
                user: TeleportUser::Actor(actor_id),
            };
            scene::push(game, SceneRequest::Teleport(by));
        } else if skill.r#type == Skill::TYPE_ESCAPE {
            system::se_play(game, &skill.sound_effect, false);
            party::use_skill(game, skill.id, actor_id, Some(actor_id));
            player::force_get_off_vehicle(game);
            let target = game.targets.escape.clone();
            player::reserve_teleport_to(game, &target);
            scene::pop_until(game, SceneKind::Map);
        }
    }
}

impl Scene for SceneSkill {
    fn update(&mut self, game: &mut Game) {
        self.help.update(game);
        self.status.window.update(game);
        self.skills.update(game);
        self.skills.update_help(game, &mut self.help);
        if game.input.is_triggered(Button::Cancel) {
            system::se_play_system(game, Sfx::Cancel);
            scene::pop(game);
        } else if game.input.is_triggered(Button::Decision) {
            self.decide(game);
        }
    }

    fn window(&self, index: usize) -> Option<&Window> {
        let windows = [&self.help.window, &self.status.window, &self.skills.window];
        windows.get(index).copied()
    }

    fn continue_(&mut self, game: &mut Game, _previous: SceneKind) {
        self.status.refresh(game);
        self.skills.refresh(game);
    }

    fn transition_out(&mut self, game: &mut Game, next: SceneKind) {
        let skill = self.skills.skill(game);
        if next == SceneKind::Map && skill.is_some_and(|skill| skill.r#type == Skill::TYPE_ESCAPE) {
            transition::init_erase(game, Type::FadeOut, None);
        } else {
            scene::default_transition_out(game);
        }
    }
}
