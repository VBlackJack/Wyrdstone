/*
 * Copyright 2026 Julien Bombled
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

//! The browser warning shown over the screens when another page changed the save.

use bevy::prelude::*;
use wyrdstone_core::Language;

use crate::platform::SafeAreaInsets;
use crate::state::{AppState, GameContext, ReadOnlyCause, NOTICE_SAVE_OTHER_TAB};
use crate::ui_style::spawn_notice_toast;

/// Draw order of the warning, above the screens and their modals.
const OTHER_TAB_NOTICE_Z: i32 = 90;

/// Root of the warning, holding the language it was written in.
#[derive(Component)]
pub struct OtherTabNotice(Language);

/// Keeps one warning on screen while another page holds the save. The village is left out: it
/// draws the notice itself, in its modals too.
pub fn show_other_tab_notice(
    mut commands: Commands,
    ctx: Res<GameContext>,
    state: Res<State<AppState>>,
    safe: Res<SafeAreaInsets>,
    notices: Query<(Entity, &OtherTabNotice)>,
) {
    let wanted = ctx.save_read_only_cause == Some(ReadOnlyCause::OtherTab)
        && matches!(
            state.get(),
            AppState::Title | AppState::Voyage | AppState::Match3 | AppState::LevelResult
        );
    let language = ctx.data.i18n.language();
    let mut shown = false;
    for (entity, notice) in &notices {
        if wanted && !shown && notice.0 == language {
            shown = true;
        } else {
            commands.entity(entity).despawn_recursive();
        }
    }
    if !wanted || shown {
        return;
    }
    commands
        .spawn((
            OtherTabNotice(language),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            },
            GlobalZIndex(OTHER_TAB_NOTICE_Z),
            PickingBehavior::IGNORE,
        ))
        .with_children(|root| {
            spawn_notice_toast(
                root,
                ctx.data.i18n.t(NOTICE_SAVE_OTHER_TAB),
                None,
                safe.bottom,
            );
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notice_app(state: AppState, cause: ReadOnlyCause) -> App {
        let mut ctx = GameContext::for_tests();
        ctx.save_read_only = true;
        ctx.save_read_only_cause = Some(cause);
        let mut app = App::new();
        app.insert_resource(ctx)
            .insert_resource(State::new(state))
            .insert_resource(SafeAreaInsets::default())
            .add_systems(Update, show_other_tab_notice);
        app.update();
        app
    }

    fn notices(app: &mut App) -> Vec<Entity> {
        app.world_mut()
            .query_filtered::<Entity, With<OtherTabNotice>>()
            .iter(app.world())
            .collect()
    }

    fn is_written(app: &mut App) -> bool {
        let line = app
            .world()
            .resource::<GameContext>()
            .data
            .i18n
            .t(NOTICE_SAVE_OTHER_TAB)
            .to_string();
        app.world_mut()
            .query::<&Text>()
            .iter(app.world())
            .any(|text| text.0 == line)
    }

    #[test]
    fn each_screen_without_its_own_notice_gets_one() {
        for state in [
            AppState::Title,
            AppState::Voyage,
            AppState::Match3,
            AppState::LevelResult,
        ] {
            let mut app = notice_app(state, ReadOnlyCause::OtherTab);
            app.update();
            app.update();

            assert_eq!(notices(&mut app).len(), 1, "{state:?}");
            assert!(is_written(&mut app), "{state:?}");
        }
    }

    #[test]
    fn the_village_and_the_other_causes_get_none() {
        let mut village = notice_app(AppState::FjordCity, ReadOnlyCause::OtherTab);
        let mut newer = notice_app(AppState::Title, ReadOnlyCause::NewerVersion);

        assert!(notices(&mut village).is_empty());
        assert!(notices(&mut newer).is_empty());
    }

    #[test]
    fn the_notice_leaves_with_its_cause() {
        let mut app = notice_app(AppState::Title, ReadOnlyCause::OtherTab);
        app.world_mut()
            .resource_mut::<GameContext>()
            .save_read_only_cause = None;

        app.update();

        assert!(notices(&mut app).is_empty());
    }

    #[test]
    fn the_notice_is_rewritten_when_the_language_changes() {
        let mut app = notice_app(AppState::Title, ReadOnlyCause::OtherTab);
        let first = notices(&mut app);
        app.world_mut()
            .resource_mut::<GameContext>()
            .data
            .i18n
            .set_language(Language::Fr);

        app.update();

        let second = notices(&mut app);
        assert_eq!(second.len(), 1);
        assert_ne!(second, first);
        assert!(is_written(&mut app));
    }
}
