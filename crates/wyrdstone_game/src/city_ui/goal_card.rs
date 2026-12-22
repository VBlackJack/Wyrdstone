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

//! The village "next goal" card: one useful thing to do, its progress and one button.

use super::{landscape_quest_card_span, spawn_small_button_colored, CityAction};
use crate::fjord_art::FjordTextures;
use crate::platform::{HudLayoutMode, SafeAreaInsets};
use crate::state::{today_day_index, ActiveModal, GameContext};
use crate::theme::*;
use crate::ui_style::panel_shadow;
use bevy::prelude::*;
use bevy::ui::FocusPolicy;
use wyrdstone_core::{next_goal, NextGoal, NextGoalKind, RewardSource};

const PORTRAIT_GAP_PX: f32 = 10.0;
const DESKTOP_MARGIN_PX: f32 = 14.0;
const PHONE_MARGIN_PX: f32 = 6.0;
const PORTRAIT_SIZE_PX: f32 = 38.0;
const BAR_HEIGHT_PX: f32 = 5.0;
const BAR_MIN_WIDTH_PX: f32 = 110.0;
const CARD_Z: i32 = 28;
const CHIP_REACH_PX: f32 = 6.0;

/// Everything the card shows for one goal.
struct GoalView {
    title: String,
    detail: Option<String>,
    speaker: Option<String>,
    button: String,
    action: CityAction,
}

fn goal_view(ctx: &GameContext, goal: &NextGoal) -> Option<GoalView> {
    let i18n = &ctx.data.i18n;
    let text = |key: &str| i18n.t(key).to_string();
    let plain = |title: String, button: &str, action: CityAction| GoalView {
        title,
        detail: None,
        speaker: None,
        button: text(button),
        action,
    };
    let quest_view = |button: &str, action: CityAction| {
        let quest = ctx.city.active_quest(&ctx.data.quests)?;
        Some(GoalView {
            title: text(&quest.title_key),
            detail: Some(text(&quest.desc_key)),
            speaker: Some(quest.speaker.clone()),
            button: text(button),
            action,
        })
    };
    let decree_view = |button: &str, action: CityAction| {
        let decree = &ctx.city.endless_decree;
        GoalView {
            title: i18n.t_fmt(
                "city.decree.banner",
                &[("num", decree.decree_number().to_string())],
            ),
            detail: Some(i18n.t_fmt(
                decree.kind().desc_key(),
                &[("target", decree.target().to_string())],
            )),
            speaker: Some("odin".to_string()),
            button: text(button),
            action,
        }
    };
    let open = |modal| CityAction::ToggleModal(modal);
    Some(match &goal.kind {
        NextGoalKind::ClaimReward(source) => match source {
            RewardSource::Quest => match ctx.city.active_quest(&ctx.data.quests) {
                Some(quest) => {
                    quest_view("city.goal.claim", CityAction::ClaimQuest(quest.id.clone()))?
                }
                None => decree_view("city.goal.claim", CityAction::ClaimEndlessDecree),
            },
            RewardSource::LoginTribute => plain(
                text("city.goal.tribute"),
                "city.goal.open",
                open(ActiveModal::LoginCalendar),
            ),
            RewardSource::Bounties => plain(
                text("city.goal.bounties"),
                "city.goal.open",
                open(ActiveModal::Bounties),
            ),
            RewardSource::Feats => plain(
                text("city.goal.feats"),
                "city.goal.open",
                open(ActiveModal::Achievements),
            ),
            RewardSource::Collections => plain(
                text("city.goal.collections"),
                "city.goal.open",
                open(ActiveModal::Collections),
            ),
        },
        NextGoalKind::UpgradeBuilding { building_id } => {
            let building = ctx.data.building_by_id(building_id)?;
            plain(
                i18n.t_fmt(
                    "city.goal.upgrade",
                    &[("building", text(&building.name_key))],
                ),
                "city.goal.open",
                CityAction::InspectUpgrade(building_id.clone()),
            )
        }
        NextGoalKind::Quest { .. } => quest_view("city.goal.go", CityAction::FocusActiveQuest)?,
        NextGoalKind::EndlessDecree => decree_view("city.goal.go", CityAction::FocusActiveQuest),
        NextGoalKind::DailyTrial => plain(
            text("city.goal.daily"),
            "city.goal.play",
            CityAction::PlayDailyTrial,
        ),
        NextGoalKind::BossRaid { boss_id } => {
            let boss = ctx.data.boss_by_id(boss_id)?;
            plain(
                i18n.t_fmt("city.goal.boss", &[("boss", text(&boss.name_key))]),
                "city.goal.open",
                open(ActiveModal::Raids),
            )
        }
        NextGoalKind::Wonder => plain(
            text("city.goal.wonder"),
            "city.goal.open",
            open(ActiveModal::Wonder),
        ),
    })
}

/// The quest step still open while the card points at something else, with its progress.
fn sidelined_quest(ctx: &GameContext) -> Option<(String, u32, u32)> {
    let goal = next_goal(&ctx.city, &ctx.data, today_day_index())?;
    if matches!(
        goal.kind,
        NextGoalKind::Quest { .. }
            | NextGoalKind::EndlessDecree
            | NextGoalKind::ClaimReward(RewardSource::Quest)
    ) {
        return None;
    }
    let i18n = &ctx.data.i18n;
    if let Some(quest) = ctx.city.active_quest(&ctx.data.quests) {
        let (current, target) = ctx.city.quest_progress(quest);
        return Some((i18n.t(&quest.title_key).to_string(), current, target));
    }
    ctx.city
        .is_endless_decree_active(&ctx.data.quests)
        .then(|| {
            let decree = &ctx.city.endless_decree;
            let title = i18n.t_fmt(
                "city.decree.banner",
                &[("num", decree.decree_number().to_string())],
            );
            (title, decree.progress.min(decree.target()), decree.target())
        })
}

/// A small tappable tag that does what the quest's own "Go" button does. It takes no more
/// height than a line of text; the negative margin only widens the touch area.
fn spawn_quest_chip(parent: &mut ChildBuilder, ctx: &GameContext) {
    let Some((_, current, target)) = sidelined_quest(ctx) else {
        return;
    };
    let label = ctx.data.i18n.t_fmt(
        "city.goal.quest_chip",
        &[("cur", current.to_string()), ("target", target.to_string())],
    );
    parent
        .spawn((
            Button,
            CityAction::FocusActiveQuest,
            Node {
                flex_shrink: 0.0,
                padding: UiRect::axes(Val::Px(6.0), Val::Px(CHIP_REACH_PX)),
                margin: UiRect::vertical(Val::Px(-CHIP_REACH_PX)),
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(COLOR_PANEL_CARD),
            BorderColor(COLOR_PANEL_BORDER),
            BorderRadius::all(Val::Px(RADIUS_SM)),
        ))
        .with_children(|chip| spawn_text(chip, label, COLOR_TEXT_PRIMARY));
}

/// The goal's title; on desktop the set-aside quest sits at the right of it.
fn spawn_title_row(parent: &mut ChildBuilder, ctx: &GameContext, title: String, chip: bool) {
    parent
        .spawn(Node {
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            column_gap: Val::Px(6.0),
            width: Val::Percent(100.0),
            ..default()
        })
        .with_children(|row| {
            row.spawn(Node {
                flex_shrink: 1.0,
                min_width: Val::Px(0.0),
                ..default()
            })
            .with_children(|cell| spawn_text(cell, title, COLOR_ACCENT_GOLD));
            if chip {
                spawn_quest_chip(row, ctx);
            }
        });
}

fn card_node(hud_mode: HudLayoutMode, safe: SafeAreaInsets, window: (f32, f32)) -> Node {
    let base = Node {
        position_type: PositionType::Absolute,
        justify_content: JustifyContent::SpaceBetween,
        align_items: AlignItems::Center,
        column_gap: Val::Px(8.0),
        row_gap: Val::Px(4.0),
        padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
        border: UiRect::all(Val::Px(1.5)),
        ..default()
    };
    if hud_mode.is_portrait() {
        Node {
            left: Val::Px(PHONE_MARGIN_PX + safe.left),
            right: Val::Px(PHONE_MARGIN_PX + safe.right),
            bottom: Val::Px(PORTRAIT_BOTTOM_NAV_HEIGHT_PX + PORTRAIT_GAP_PX + safe.bottom),
            ..base
        }
    } else {
        // In landscape the card sits in the bay between the shrine and the meadery.
        let is_phone = hud_mode.is_phone_landscape();
        let (left, width) = landscape_quest_card_span(window.0, window.1, is_phone);
        let (bottom, padding) = if is_phone {
            (PHONE_MARGIN_PX, UiRect::axes(Val::Px(6.0), Val::Px(3.0)))
        } else {
            (DESKTOP_MARGIN_PX, UiRect::axes(Val::Px(10.0), Val::Px(7.0)))
        };
        Node {
            left: Val::Px(left),
            bottom: Val::Px(bottom + safe.bottom),
            width: Val::Px(width),
            padding,
            ..base
        }
    }
}

fn spawn_text(parent: &mut ChildBuilder, text: String, color: Color) {
    parent.spawn((
        Text::new(text),
        TextFont {
            font_size: FONT_SMALL,
            ..default()
        },
        TextColor(color),
    ));
}

fn spawn_progress(
    parent: &mut ChildBuilder,
    ctx: &GameContext,
    goal: &NextGoal,
    hud_mode: HudLayoutMode,
) {
    // The narrow landscape card lets the bar give way to the counter.
    let bar_min_width = if hud_mode.is_phone_landscape() {
        0.0
    } else {
        BAR_MIN_WIDTH_PX
    };
    let ready = goal.current >= goal.target;
    let fill = if ready {
        COLOR_ACCENT_GREEN
    } else {
        COLOR_ACCENT_TEAL
    };
    parent
        .spawn(Node {
            align_items: AlignItems::Center,
            column_gap: Val::Px(6.0),
            margin: UiRect::top(Val::Px(2.0)),
            width: Val::Percent(100.0),
            ..default()
        })
        .with_children(|row| {
            row.spawn((
                Node {
                    flex_grow: 1.0,
                    min_width: Val::Px(bar_min_width),
                    height: Val::Px(BAR_HEIGHT_PX),
                    overflow: Overflow::clip(),
                    ..default()
                },
                BackgroundColor(COLOR_PANEL_DARK),
                BorderRadius::all(Val::Px(3.0)),
            ))
            .with_children(|track| {
                track.spawn((
                    Node {
                        width: Val::Percent(goal.fraction() * 100.0),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                    BackgroundColor(fill),
                ));
            });
            // A ready goal has nothing left to count.
            if !ready {
                spawn_text(
                    row,
                    ctx.data.i18n.t_fmt(
                        "city.panel.quests.progress",
                        &[
                            ("cur", goal.current.to_string()),
                            ("target", goal.target.to_string()),
                        ],
                    ),
                    COLOR_TEXT_MUTED,
                );
            }
            // A landscape phone has no title row, so the quest shares this one.
            if hud_mode.is_phone_landscape() {
                spawn_quest_chip(row, ctx);
            }
        });
}

pub(super) fn spawn_goal_card(
    viewport: &mut ChildBuilder,
    ctx: &GameContext,
    fjord_art: &FjordTextures,
    hud_mode: HudLayoutMode,
    safe: SafeAreaInsets,
    window: (f32, f32),
) {
    let Some(goal) = next_goal(&ctx.city, &ctx.data, today_day_index()) else {
        return;
    };
    let Some(view) = goal_view(ctx, &goal) else {
        return;
    };
    viewport
        .spawn((
            FocusPolicy::Block,
            Interaction::default(),
            card_node(hud_mode, safe, window),
            BackgroundColor(Color::srgba(0.06, 0.09, 0.14, 0.90)),
            BorderColor(COLOR_ACCENT_GOLD),
            BorderRadius::all(Val::Px(RADIUS_MD)),
            panel_shadow(),
            ZIndex(CARD_Z),
        ))
        .with_children(|card| {
            card.spawn(Node {
                align_items: AlignItems::Center,
                column_gap: Val::Px(8.0),
                flex_grow: 1.0,
                flex_shrink: 1.0,
                flex_basis: Val::Px(0.0),
                min_width: Val::Px(0.0),
                ..default()
            })
            .with_children(|left| {
                let portrait = view
                    .speaker
                    .as_deref()
                    // A phone has no width for a face beside the longest goal.
                    .filter(|_| !hud_mode.is_mobile())
                    .and_then(|speaker| fjord_art.portrait(speaker));
                if let Some(image) = portrait {
                    left.spawn((
                        ImageNode::new(image),
                        Node {
                            width: Val::Px(PORTRAIT_SIZE_PX),
                            height: Val::Px(PORTRAIT_SIZE_PX),
                            flex_shrink: 0.0,
                            border: UiRect::all(Val::Px(1.5)),
                            ..default()
                        },
                        BorderColor(COLOR_ACCENT_GOLD),
                        BorderRadius::all(Val::Px(RADIUS_SM)),
                    ));
                }
                left.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(1.0),
                    flex_grow: 1.0,
                    flex_shrink: 1.0,
                    min_width: Val::Px(0.0),
                    ..default()
                })
                .with_children(|info| {
                    // A landscape phone drops the title and keeps what there is to do.
                    let phone = hud_mode.is_phone_landscape();
                    // Portrait has the bottom bar's "Quest" button for the same tap.
                    let chip_on_title = !phone && !hud_mode.is_portrait();
                    let title = (!phone).then(|| view.title.clone());
                    match (title, view.detail.clone()) {
                        (Some(title), detail) => {
                            spawn_title_row(info, ctx, title, chip_on_title);
                            if let Some(detail) = detail {
                                spawn_text(info, detail, COLOR_TEXT_PRIMARY);
                            }
                        }
                        (None, Some(detail)) => spawn_text(info, detail, COLOR_TEXT_PRIMARY),
                        (None, None) => spawn_text(info, view.title.clone(), COLOR_ACCENT_GOLD),
                    }
                    spawn_progress(info, ctx, &goal, hud_mode);
                });
            });
            let bg = if goal.current >= goal.target {
                COLOR_ACCENT_GREEN
            } else {
                COLOR_ACCENT_TEAL
            };
            let fg = COLOR_TEXT_ON_ACCENT;
            // The label stays on one line; the text column is the one that wraps.
            card.spawn(Node {
                flex_direction: FlexDirection::Column,
                flex_shrink: 0.0,
                ..default()
            })
            .with_children(|slot| {
                spawn_small_button_colored(slot, &view.button, view.action, bg, fg, true);
            });
        });
}
