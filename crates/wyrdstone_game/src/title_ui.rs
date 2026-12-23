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

//! Full-bleed painted Title screen with floating sculpted emblem, aurora ambience, and play entry.

use crate::audio::{toggle_mute, BgmTrack, SoundBank};
use crate::fjord_art::FjordTextures;
use crate::platform::{HudLayoutMode, SafeAreaInsets};
use crate::scroll::{PressArm, UiScrollMemory};
use crate::state::{AppState, GameContext, NOTICE_SAVE_OTHER_TAB, NOTICE_SAVE_WRITE_FAILED};
use crate::theme::*;
use crate::ui_style::{
    button_shadow, display_font, gold_glow_shadow, panel_shadow, sliced_gold_button_image,
    sliced_panel_image, spawn_cover_image, spawn_notice_toast, ToastLife,
    NOTICE_TOAST_DURATION_SECS,
};
use crate::vfx_art::VfxTextures;
use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssetUsages;
#[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))]
use bevy::window::{MonitorSelection, PrimaryWindow, WindowMode, WindowResized};
#[cfg(any(target_os = "android", target_arch = "wasm32"))]
use bevy::window::{PrimaryWindow, WindowResized};

const TITLE_WIDE_JPG: &[u8] = include_bytes!("../../../assets/sprites/title_wide.jpg");
const TITLE_TALL_JPG: &[u8] = include_bytes!("../../../assets/sprites/title_tall.jpg");
const TITLE_SCRIM_ALPHA: f32 = 0.14;

const TITLE_SNOWFLAKE_COUNT: usize = 26;
const TITLE_CONTENT_GAP_PX: f32 = 10.0;
const TITLE_UTIL_BTN_MIN_WIDTH_PX: f32 = 132.0;
/// The confirmation is live on the next frame: a double tap must not erase the saga.
const CONFIRM_RESET_GUARD_SECS: f32 = 0.6;

#[derive(Component)]
pub struct TitleRoot;

/// The title painting in use. Only the one matching the window shape is decoded.
#[derive(Resource, Default)]
pub struct TitleArt(Option<TitlePainting>);

#[derive(Clone)]
struct TitlePainting {
    tall: bool,
    image: Handle<Image>,
    aspect: f32,
}

impl TitleArt {
    fn painting(&mut self, images: &mut Assets<Image>, tall: bool) -> Option<TitlePainting> {
        if self.0.as_ref().is_none_or(|p| p.tall != tall) {
            let bytes = if tall { TITLE_TALL_JPG } else { TITLE_WIDE_JPG };
            match Image::from_buffer(
                bytes,
                ImageType::Extension("jpg"),
                CompressedImageFormats::NONE,
                true,
                ImageSampler::linear(),
                RenderAssetUsages::RENDER_WORLD,
            ) {
                Ok(image) => {
                    let aspect = image.width() as f32 / image.height().max(1) as f32;
                    self.0 = Some(TitlePainting {
                        tall,
                        image: images.add(image),
                        aspect,
                    });
                }
                Err(err) => warn!("Failed to decode the title painting: {err}"),
            }
        }
        self.0.clone()
    }
}

fn is_tall(window: Option<&Window>) -> bool {
    window.is_some_and(|w| w.height() > w.width())
}

#[derive(Component)]
pub struct TitleLogoFloat;

#[derive(Component)]
pub struct TitleSnowflake {
    pub base_x_pct: f32,
    pub base_y_pct: f32,
    pub x_pct: f32,
    pub y_pct: f32,
    pub speed_y: f32,
    pub phase: f32,
}

#[derive(Component, Clone, Copy)]
pub enum TitleAction {
    EnterFjord,
    NewSaga,
    ToggleLanguage,
    ToggleAudio,
    #[cfg(not(target_os = "android"))]
    ToggleFullscreen,
    #[cfg(target_arch = "wasm32")]
    EnterFullscreen(crate::platform::FullscreenOrientation),
}

fn title_is_fullscreen(
    #[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))] window: Option<&Window>,
) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        crate::platform::is_web_fullscreen()
    }
    #[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))]
    {
        window.is_some_and(|w| !matches!(w.mode, WindowMode::Windowed))
    }
    #[cfg(target_os = "android")]
    {
        false
    }
}

/// Spawns the Title screen hierarchy.
#[allow(clippy::too_many_arguments, reason = "Bevy system parameters")]
pub fn setup_title_ui(
    mut commands: Commands,
    ctx: Res<GameContext>,
    fjord_art: Res<FjordTextures>,
    vfx: Res<VfxTextures>,
    sound_bank: Res<SoundBank>,
    safe_area: Res<SafeAreaInsets>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut title_art: ResMut<TitleArt>,
    mut images: ResMut<Assets<Image>>,
) {
    let win_opt = windows.get_single().ok();
    let hud_mode = win_opt
        .map(|w| HudLayoutMode::from_viewport(w.width(), w.height()))
        .unwrap_or_default();
    let is_fullscreen = title_is_fullscreen(
        #[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))]
        win_opt,
    );
    spawn_title_tree(
        &mut commands,
        &ctx,
        &fjord_art,
        &vfx,
        sound_bank.muted,
        *safe_area,
        is_fullscreen,
        hud_mode,
        title_art.painting(&mut images, is_tall(win_opt)),
    );
}

/// Cleans up Title screen entities on state exit.
pub fn cleanup_title_ui(
    mut commands: Commands,
    mut ctx: ResMut<GameContext>,
    roots: Query<Entity, With<TitleRoot>>,
    mut title_art: ResMut<TitleArt>,
) {
    title_art.0 = None;
    // A notice shown on the Title screen has been seen: do not repeat it on the hub. The
    // read-only save warning stays until the player restarts. New Saga leaves this screen as it
    // saves, so a browser save refused then has not been seen yet.
    let write_failed = ctx.status_notice_key.as_deref() == Some(NOTICE_SAVE_WRITE_FAILED);
    if !ctx.save_read_only && !write_failed {
        ctx.status_notice_key = None;
    }
    for entity in &roots {
        commands.entity(entity).try_despawn_recursive();
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_title_tree(
    commands: &mut Commands,
    ctx: &GameContext,
    fjord_art: &FjordTextures,
    vfx: &VfxTextures,
    muted: bool,
    safe: SafeAreaInsets,
    is_fullscreen: bool,
    hud_mode: HudLayoutMode,
    painting: Option<TitlePainting>,
) {
    let i18n = &ctx.data.i18n;
    let is_phone_landscape = hud_mode.is_phone_landscape();
    let is_mobile = hud_mode.is_mobile();
    #[cfg(target_os = "android")]
    let _ = is_fullscreen;
    let play_label = if ctx.has_existing_save {
        i18n.t("app.title.button.continue")
    } else {
        i18n.t("app.title.button.play")
    };
    let sound_label = if muted {
        i18n.t("app.audio.off")
    } else {
        i18n.t("app.audio.on")
    };

    commands
        .spawn((
            TitleRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                overflow: Overflow::clip(),
                ..default()
            },
        ))
        .with_children(|bg| {
            if let Some(painting) = painting {
                spawn_cover_image(bg, painting.image, painting.aspect);
            }

            // Gentle textured snow drifting over the fjord.
            for i in 0..TITLE_SNOWFLAKE_COUNT {
                let x_pct = ((i * 37 + 11) % 98) as f32;
                let y_pct = ((i * 53 + 7) % 98) as f32;
                let size = 4.0 + (i % 4) as f32 * 2.2;
                bg.spawn((
                    TitleSnowflake {
                        base_x_pct: x_pct,
                        base_y_pct: y_pct,
                        x_pct,
                        y_pct,
                        speed_y: 3.2 + (i % 5) as f32 * 1.1,
                        phase: i as f32 * 0.9,
                    },
                    ImageNode::new(vfx.soft_orb.clone())
                        .with_color(Color::srgba(0.92, 0.97, 1.0, 0.55)),
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Percent(x_pct),
                        top: Val::Percent(y_pct),
                        width: Val::Px(size),
                        height: Val::Px(size),
                        ..default()
                    },
                    PickingBehavior::IGNORE,
                ));
            }

            // Light scrim: the logo sits in the sky, the buttons over the calm water.
            bg.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    padding: UiRect {
                        left: Val::Px(if is_mobile { 10.0 } else { 14.0 } + safe.left),
                        right: Val::Px(if is_mobile { 10.0 } else { 14.0 } + safe.right),
                        top: Val::Px(if is_mobile { 8.0 } else { 12.0 } + safe.top),
                        bottom: Val::Px(if is_mobile { 8.0 } else { 12.0 } + safe.bottom),
                    },
                    overflow: Overflow::clip(),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.03, 0.06, 0.11, TITLE_SCRIM_ALPHA)),
            ))
            .with_children(|content| {
                let group = || Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(if is_phone_landscape {
                        6.0
                    } else {
                        TITLE_CONTENT_GAP_PX
                    }),
                    ..default()
                };
                content.spawn(group()).with_children(|parent| {
                    // Floating transparent sculpted WYRDSTONE emblem directly over the fjord sky.
                    parent
                        .spawn((
                            TitleLogoFloat,
                            Node {
                                max_width: Val::Percent(92.0),
                                max_height: if is_phone_landscape {
                                    Val::Vh(18.0)
                                } else {
                                    Val::Vh(24.0)
                                },
                                flex_direction: FlexDirection::Column,
                                align_items: AlignItems::Center,
                                flex_shrink: 1.0,
                                margin: UiRect::bottom(Val::Px(2.0)),
                                ..default()
                            },
                        ))
                        .with_children(|hero| {
                            hero.spawn((
                                ImageNode::new(fjord_art.logo.clone()),
                                Node {
                                    width: Val::Px(if is_phone_landscape { 270.0 } else { 520.0 }),
                                    max_width: Val::Percent(100.0),
                                    max_height: if is_phone_landscape {
                                        Val::Vh(18.0)
                                    } else {
                                        Val::Vh(24.0)
                                    },
                                    flex_shrink: 1.0,
                                    aspect_ratio: Some(16.0 / 9.0),
                                    ..default()
                                },
                            ));
                        });

                    // Sleek carved Nordic subtitle & lore plaque (9-slice stone & bronze frame).
                    parent
                        .spawn((
                            sliced_panel_image(vfx),
                            Node {
                                max_width: Val::Percent(92.0),
                                flex_direction: FlexDirection::Column,
                                align_items: AlignItems::Center,
                                row_gap: Val::Px(4.0),
                                padding: if is_phone_landscape {
                                    UiRect::axes(Val::Px(14.0), Val::Px(7.0))
                                } else if is_mobile {
                                    UiRect::axes(Val::Px(16.0), Val::Px(10.0))
                                } else {
                                    UiRect::axes(Val::Px(24.0), Val::Px(12.0))
                                },
                                ..default()
                            },
                            panel_shadow(),
                        ))
                        .with_children(|plaque| {
                            plaque.spawn((
                                Text::new(i18n.t("app.title.subtitle")),
                                display_font(
                                    fjord_art,
                                    if is_phone_landscape {
                                        FONT_BODY
                                    } else {
                                        FONT_HEADING + 2.0
                                    },
                                ),
                                TextColor(COLOR_ACCENT_GOLD),
                                TextLayout::new_with_justify(JustifyText::Center),
                            ));
                            plaque.spawn((
                                Text::new(i18n.t("app.title.footer")),
                                TextFont {
                                    font_size: if is_mobile { FONT_SMALL } else { FONT_BODY },
                                    ..default()
                                },
                                TextColor(COLOR_TEXT_MUTED),
                                TextLayout::new_with_justify(JustifyText::Center),
                            ));
                        });
                });
                content.spawn(group()).with_children(|parent| {
                    // Primary sculpted forged-gold Play button (9-slice).
                    parent
                        .spawn((
                            Button,
                            TitleAction::EnterFjord,
                            sliced_gold_button_image(vfx),
                            Node {
                                width: Val::Px(if is_phone_landscape { 260.0 } else { 320.0 }),
                                max_width: Val::Percent(92.0),
                                height: Val::Px(if is_phone_landscape { 46.0 } else { 58.0 }),
                                border: UiRect::all(Val::Px(2.5)),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                ..default()
                            },
                            BackgroundColor(Color::NONE),
                            BorderColor(Color::NONE),
                            BorderRadius::all(Val::Px(12.0)),
                            gold_glow_shadow(),
                        ))
                        .with_children(|btn| {
                            btn.spawn((
                                Text::new(play_label),
                                display_font(
                                    fjord_art,
                                    if is_phone_landscape {
                                        FONT_BODY + 1.0
                                    } else {
                                        FONT_HEADING + 1.0
                                    },
                                ),
                                TextColor(COLOR_TEXT_DARK),
                            ));
                        });

                    // Utility buttons row (Language + Audio + Optional New Saga)
                    parent
                        .spawn(Node {
                            column_gap: Val::Px(if is_phone_landscape { 8.0 } else { 12.0 }),
                            row_gap: Val::Px(if is_phone_landscape { 6.0 } else { 8.0 }),
                            flex_wrap: FlexWrap::Wrap,
                            justify_content: JustifyContent::Center,
                            ..default()
                        })
                        .with_children(|row| {
                            let mut util_btns: Vec<(&str, TitleAction, Color)> = vec![
                                (
                                    i18n.t("app.title.button.language"),
                                    TitleAction::ToggleLanguage,
                                    Color::srgba(0.10, 0.14, 0.22, 0.90),
                                ),
                                (
                                    sound_label,
                                    TitleAction::ToggleAudio,
                                    Color::srgba(0.10, 0.14, 0.22, 0.90),
                                ),
                            ];
                            if ctx.has_existing_save {
                                let (lbl, col) = if ctx.confirm_reset {
                                    (
                                        i18n.t("app.title.button.confirm_reset"),
                                        COLOR_ACCENT_CRIMSON,
                                    )
                                } else {
                                    (
                                        i18n.t("app.title.button.new_saga"),
                                        Color::srgba(0.24, 0.12, 0.14, 0.92),
                                    )
                                };
                                util_btns.push((lbl, TitleAction::NewSaga, col));
                            }
                            #[cfg(target_arch = "wasm32")]
                            if crate::platform::is_fullscreen_supported() {
                                if crate::platform::is_orientation_lock_supported() {
                                    util_btns.push((
                                        i18n.t("app.display.fullscreen_portrait"),
                                        TitleAction::EnterFullscreen(
                                            crate::platform::FullscreenOrientation::Portrait,
                                        ),
                                        Color::srgba(0.10, 0.14, 0.22, 0.90),
                                    ));
                                    util_btns.push((
                                        i18n.t("app.display.fullscreen_landscape"),
                                        TitleAction::EnterFullscreen(
                                            crate::platform::FullscreenOrientation::Landscape,
                                        ),
                                        Color::srgba(0.10, 0.14, 0.22, 0.90),
                                    ));
                                    if is_fullscreen {
                                        util_btns.push((
                                            i18n.t("app.display.windowed"),
                                            TitleAction::ToggleFullscreen,
                                            COLOR_ACCENT_TEAL,
                                        ));
                                    }
                                } else {
                                    let fs_lbl = if is_fullscreen {
                                        i18n.t("app.display.windowed")
                                    } else {
                                        i18n.t("app.display.fullscreen")
                                    };
                                    util_btns.push((
                                        fs_lbl,
                                        TitleAction::ToggleFullscreen,
                                        if is_fullscreen {
                                            COLOR_ACCENT_TEAL
                                        } else {
                                            Color::srgba(0.10, 0.14, 0.22, 0.90)
                                        },
                                    ));
                                }
                            }
                            #[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))]
                            if crate::platform::is_fullscreen_supported() {
                                let fs_lbl = if is_fullscreen {
                                    i18n.t("app.display.windowed")
                                } else {
                                    i18n.t("app.display.fullscreen")
                                };
                                util_btns.push((
                                    fs_lbl,
                                    TitleAction::ToggleFullscreen,
                                    if is_fullscreen {
                                        COLOR_ACCENT_TEAL
                                    } else {
                                        Color::srgba(0.10, 0.14, 0.22, 0.90)
                                    },
                                ));
                            }
                            for (label, act, bg_col) in util_btns {
                                row.spawn((
                                    Button,
                                    act,
                                    Node {
                                        min_width: Val::Px(if is_mobile {
                                            104.0
                                        } else {
                                            TITLE_UTIL_BTN_MIN_WIDTH_PX
                                        }),
                                        min_height: Val::Px(MIN_TOUCH_TARGET_PX),
                                        padding: if is_phone_landscape {
                                            UiRect::axes(Val::Px(10.0), Val::Px(6.0))
                                        } else {
                                            UiRect::axes(Val::Px(14.0), Val::Px(8.0))
                                        },
                                        justify_content: JustifyContent::Center,
                                        align_items: AlignItems::Center,
                                        border: UiRect::all(Val::Px(1.5)),
                                        ..default()
                                    },
                                    BackgroundColor(bg_col),
                                    BorderColor(COLOR_PANEL_BORDER),
                                    BorderRadius::all(Val::Px(10.0)),
                                    button_shadow(),
                                ))
                                .with_children(|btn| {
                                    btn.spawn((
                                        Text::new(label),
                                        TextFont {
                                            font_size: if is_mobile {
                                                FONT_SMALL
                                            } else {
                                                FONT_BODY
                                            },
                                            ..default()
                                        },
                                        TextColor(title_util_text_color(bg_col)),
                                        TextLayout::new_with_justify(JustifyText::Center),
                                    ));
                                });
                            }
                        });
                });
            });

            // Save and recovery notices (restored from backup, read-only, unreadable save).
            // The web build draws the other-tab warning itself, over this screen.
            let notice = ctx
                .status_notice_key
                .as_ref()
                .filter(|key| key.as_str() != NOTICE_SAVE_OTHER_TAB);
            if let Some(notice_key) = notice {
                let life = (!ctx.save_read_only).then_some(NOTICE_TOAST_DURATION_SECS);
                spawn_notice_toast(bg, i18n.t(notice_key), life, safe.bottom);
            }
        });
}

/// Chooses readable foreground contrast for Title utility buttons.
fn title_util_text_color(bg_col: Color) -> Color {
    if bg_col == COLOR_ACCENT_TEAL {
        COLOR_TEXT_ON_ACCENT
    } else {
        COLOR_TEXT_PRIMARY
    }
}

/// Animates the floating WYRDSTONE emblem and snowfall on the Title screen via GPU transforms.
#[allow(clippy::type_complexity)]
pub fn animate_title_ambience(
    time: Res<Time>,
    ctx: Res<GameContext>,
    parent_nodes: Query<&ComputedNode, (Without<TitleLogoFloat>, Without<TitleSnowflake>)>,
    mut logos: Query<
        (&ComputedNode, &mut Transform),
        (With<TitleLogoFloat>, Without<TitleSnowflake>),
    >,
    mut flakes: Query<(&mut TitleSnowflake, &Parent, &mut Transform), Without<TitleLogoFloat>>,
) {
    if ctx.reduced_motion {
        return;
    }
    let dt = time.delta_secs();
    let elapsed = time.elapsed_secs();

    let float_px = (elapsed * 1.6).sin() * 5.0;
    for (computed, mut tf) in &mut logos {
        let scale_factor = computed.inverse_scale_factor().max(0.01).recip();
        tf.translation.y += float_px * scale_factor;
    }

    for (mut flake, parent, mut tf) in &mut flakes {
        flake.y_pct += flake.speed_y * dt;
        if flake.y_pct > 102.0 {
            flake.y_pct = -3.0;
        }
        let sway = (elapsed * 1.1 + flake.phase).sin() * 1.4;
        let target_x = (flake.x_pct + sway).clamp(0.0, 99.0);
        let psize = parent_nodes
            .get(parent.get())
            .map(|n| n.size())
            .unwrap_or(Vec2::ZERO);
        tf.translation.x += (target_x - flake.base_x_pct) * 0.01 * psize.x;
        tf.translation.y += (flake.y_pct - flake.base_y_pct) * 0.01 * psize.y;
    }
}

type TitleButtonQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Interaction,
        &'static TitleAction,
        &'static mut BackgroundColor,
        Option<&'static mut ImageNode>,
        Option<&'static Children>,
    ),
    Changed<Interaction>,
>;

type TitleFocusQuery<'w, 's> =
    Query<'w, 's, (Entity, &'static TitleAction, &'static mut BorderColor), Without<ToastLife>>;

/// Handles clicks and keyboard shortcuts (`Tab`/`Arrows`, `Enter`/`Space`, `Escape`) on Title.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn handle_title_buttons(
    mut commands: Commands,
    time: Res<Time>,
    mut toasts: Query<(Entity, &mut ToastLife)>,
    keys: Res<ButtonInput<KeyCode>>,
    mut ctx: ResMut<GameContext>,
    fjord_art: Res<FjordTextures>,
    vfx: Res<VfxTextures>,
    mut sound_bank: ResMut<SoundBank>,
    mut bgm_sinks: Query<&mut AudioSink, With<BgmTrack>>,
    mut next_state: ResMut<NextState<AppState>>,
    roots: Query<Entity, With<TitleRoot>>,
    #[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))] mut windows: Query<
        &mut Window,
        With<PrimaryWindow>,
    >,
    #[cfg(any(target_os = "android", target_arch = "wasm32"))] windows: Query<
        &Window,
        With<PrimaryWindow>,
    >,
    (
        touches,
        scroll_mem,
        safe_area,
        mut press_arm,
        mut focus_idx,
        mut prev_fullscreen,
        mut prev_hud_mode,
        mut resize_events,
        mut title_art,
        mut images,
        mut prev_tall,
        mut confirm_secs,
    ): (
        Res<Touches>,
        Res<UiScrollMemory>,
        Res<SafeAreaInsets>,
        Local<PressArm>,
        Local<Option<usize>>,
        Local<Option<bool>>,
        Local<Option<HudLayoutMode>>,
        EventReader<WindowResized>,
        ResMut<TitleArt>,
        ResMut<Assets<Image>>,
        Local<Option<bool>>,
        Local<f32>,
    ),
    mut buttons: TitleButtonQuery,
    mut focus_buttons: TitleFocusQuery,
    mut text_colors: Query<&mut TextColor>,
) {
    // How long the reset confirmation has been asked for.
    *confirm_secs = if ctx.confirm_reset {
        *confirm_secs + time.delta_secs()
    } else {
        0.0
    };

    let mut hud_mode_now = prev_hud_mode.unwrap_or_else(|| {
        windows
            .get_single()
            .map(|w| HudLayoutMode::from_viewport(w.width(), w.height()))
            .unwrap_or_default()
    });
    for ev in resize_events.read() {
        if ev.width.is_finite() && ev.height.is_finite() && ev.width >= 100.0 && ev.height >= 100.0
        {
            hud_mode_now = HudLayoutMode::from_viewport(ev.width, ev.height);
        }
    }
    let mode_changed = match *prev_hud_mode {
        None => {
            *prev_hud_mode = Some(hud_mode_now);
            false
        }
        Some(prev) if prev != hud_mode_now => {
            *prev_hud_mode = Some(hud_mode_now);
            true
        }
        _ => false,
    };

    let tall_now = is_tall(windows.get_single().ok());
    let tall_changed = prev_tall
        .replace(tall_now)
        .is_some_and(|prev| prev != tall_now);
    let painting = title_art.painting(&mut images, tall_now);

    let fs_now = {
        #[cfg(all(not(target_os = "android"), not(target_arch = "wasm32")))]
        {
            title_is_fullscreen(windows.get_single().ok())
        }
        #[cfg(not(all(not(target_os = "android"), not(target_arch = "wasm32"))))]
        {
            title_is_fullscreen()
        }
    };
    let fs_changed = match *prev_fullscreen {
        None => {
            *prev_fullscreen = Some(fs_now);
            false
        }
        Some(prev) if prev != fs_now => {
            *prev_fullscreen = Some(fs_now);
            true
        }
        _ => false,
    };

    for (entity, mut life) in &mut toasts {
        life.0 -= time.delta_secs();
        if life.0 <= 0.0 {
            commands.entity(entity).try_despawn_recursive();
            if !ctx.save_read_only {
                ctx.status_notice_key = None;
            }
        }
    }

    if fs_changed || mode_changed || tall_changed {
        for entity in &roots {
            commands.entity(entity).try_despawn_recursive();
        }
        spawn_title_tree(
            &mut commands,
            &ctx,
            &fjord_art,
            &vfx,
            sound_bank.muted,
            *safe_area,
            fs_now,
            hud_mode_now,
            painting.clone(),
        );
        return;
    }

    if keys.just_pressed(KeyCode::Escape) && ctx.confirm_reset {
        ctx.confirm_reset = false;
        *focus_idx = None;
        for entity in &roots {
            commands.entity(entity).try_despawn_recursive();
        }
        spawn_title_tree(
            &mut commands,
            &ctx,
            &fjord_art,
            &vfx,
            sound_bank.muted,
            *safe_area,
            fs_now,
            hud_mode_now,
            painting.clone(),
        );
        return;
    }

    let focus_step: Option<isize> = if keys.just_pressed(KeyCode::Tab) {
        if keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight) {
            Some(-1)
        } else {
            Some(1)
        }
    } else if keys.just_pressed(KeyCode::ArrowDown) || keys.just_pressed(KeyCode::ArrowRight) {
        Some(1)
    } else if keys.just_pressed(KeyCode::ArrowUp) || keys.just_pressed(KeyCode::ArrowLeft) {
        Some(-1)
    } else {
        None
    };

    if let Some(step) = focus_step {
        let count = focus_buttons.iter().count();
        if count > 0 {
            let next = match *focus_idx {
                Some(cur) => ((cur as isize + step).rem_euclid(count as isize)) as usize,
                None => {
                    if step >= 0 {
                        0
                    } else {
                        count - 1
                    }
                }
            };
            *focus_idx = Some(next);
            for (idx, (_, action, mut border)) in focus_buttons.iter_mut().enumerate() {
                if idx == next {
                    border.0 = COLOR_ACCENT_GOLD_HOVER;
                } else {
                    border.0 = match action {
                        TitleAction::EnterFjord => Color::NONE,
                        _ => COLOR_PANEL_BORDER,
                    };
                }
            }
        }
        return;
    }

    let mut triggered_actions: Vec<TitleAction> = Vec::new();
    if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space) {
        let chosen = focus_idx
            .and_then(|idx| focus_buttons.iter().nth(idx).map(|(_, act, _)| *act))
            .unwrap_or(TitleAction::EnterFjord);
        triggered_actions.push(chosen);
    }

    if sound_bank.is_changed() && !sound_bank.is_added() {
        for entity in &roots {
            commands.entity(entity).try_despawn_recursive();
        }
        spawn_title_tree(
            &mut commands,
            &ctx,
            &fjord_art,
            &vfx,
            sound_bank.muted,
            *safe_area,
            fs_now,
            hud_mode_now,
            painting.clone(),
        );
        return;
    }

    // Actions fire on release so a touch that starts a scroll never triggers a button.
    let tapped = press_arm.completed_taps(
        buttons.iter().map(|(entity, i, ..)| (entity, *i)),
        &touches,
        &scroll_mem,
    );
    for (entity, _, action, ..) in &buttons {
        if tapped.contains(&entity) {
            triggered_actions.push(*action);
        }
    }
    if let Some(action) = triggered_actions.into_iter().next() {
        match action {
            TitleAction::EnterFjord => {
                ctx.confirm_reset = false;
                *focus_idx = None;
                next_state.set(AppState::FjordCity);
                return;
            }
            TitleAction::NewSaga => {
                if ctx.confirm_reset {
                    if *confirm_secs < CONFIRM_RESET_GUARD_SECS {
                        // An early tap restarts the wait, so a burst of taps never erases.
                        *confirm_secs = 0.0;
                        return;
                    }
                    if ctx.reset_saga() {
                        *focus_idx = None;
                        next_state.set(AppState::FjordCity);
                    } else {
                        // The save could not be replaced: stay here, notice is set.
                        ctx.confirm_reset = false;
                        *focus_idx = None;
                        for entity in &roots {
                            commands.entity(entity).try_despawn_recursive();
                        }
                        spawn_title_tree(
                            &mut commands,
                            &ctx,
                            &fjord_art,
                            &vfx,
                            sound_bank.muted,
                            *safe_area,
                            fs_now,
                            hud_mode_now,
                            painting.clone(),
                        );
                    }
                } else {
                    ctx.confirm_reset = true;
                    *focus_idx = None;
                    for entity in &roots {
                        commands.entity(entity).try_despawn_recursive();
                    }
                    spawn_title_tree(
                        &mut commands,
                        &ctx,
                        &fjord_art,
                        &vfx,
                        sound_bank.muted,
                        *safe_area,
                        fs_now,
                        hud_mode_now,
                        painting.clone(),
                    );
                }
                return;
            }
            TitleAction::ToggleLanguage => {
                ctx.confirm_reset = false;
                ctx.data.i18n.toggle_language();
                ctx.persist();
                for entity in &roots {
                    commands.entity(entity).try_despawn_recursive();
                }
                spawn_title_tree(
                    &mut commands,
                    &ctx,
                    &fjord_art,
                    &vfx,
                    sound_bank.muted,
                    *safe_area,
                    fs_now,
                    hud_mode_now,
                    painting.clone(),
                );
                return;
            }
            TitleAction::ToggleAudio => {
                ctx.confirm_reset = false;
                // The title rebuilds on the next frame through `sound_bank` change detection.
                toggle_mute(&mut ctx, &mut sound_bank, &mut bgm_sinks);
                return;
            }
            #[cfg(not(target_os = "android"))]
            TitleAction::ToggleFullscreen => {
                ctx.confirm_reset = false;
                #[cfg(target_arch = "wasm32")]
                {
                    crate::platform::toggle_web_fullscreen();
                    let next_fs = crate::platform::is_web_fullscreen();
                    *prev_fullscreen = Some(next_fs);
                    for entity in &roots {
                        commands.entity(entity).try_despawn_recursive();
                    }
                    spawn_title_tree(
                        &mut commands,
                        &ctx,
                        &fjord_art,
                        &vfx,
                        sound_bank.muted,
                        *safe_area,
                        next_fs,
                        hud_mode_now,
                        painting.clone(),
                    );
                }
                #[cfg(not(target_arch = "wasm32"))]
                if let Ok(mut win) = windows.get_single_mut() {
                    let next_mode = match win.mode {
                        WindowMode::Windowed => {
                            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
                        }
                        _ => WindowMode::Windowed,
                    };
                    let next_fs = !matches!(next_mode, WindowMode::Windowed);
                    win.mode = next_mode;
                    *prev_fullscreen = Some(next_fs);
                    for entity in &roots {
                        commands.entity(entity).try_despawn_recursive();
                    }
                    spawn_title_tree(
                        &mut commands,
                        &ctx,
                        &fjord_art,
                        &vfx,
                        sound_bank.muted,
                        *safe_area,
                        next_fs,
                        hud_mode_now,
                        painting.clone(),
                    );
                }
                return;
            }
            #[cfg(target_arch = "wasm32")]
            TitleAction::EnterFullscreen(ori) => {
                ctx.confirm_reset = false;
                crate::platform::enter_web_fullscreen(ori);
                let next_fs = crate::platform::is_web_fullscreen();
                *prev_fullscreen = Some(next_fs);
                for entity in &roots {
                    commands.entity(entity).try_despawn_recursive();
                }
                spawn_title_tree(
                    &mut commands,
                    &ctx,
                    &fjord_art,
                    &vfx,
                    sound_bank.muted,
                    *safe_area,
                    next_fs,
                    hud_mode_now,
                    painting.clone(),
                );
                return;
            }
        }
    }

    for (_, interaction, action, mut bg, img_opt, children_opt) in &mut buttons {
        match *interaction {
            Interaction::Pressed => {}
            Interaction::Hovered => match action {
                TitleAction::EnterFjord => {
                    if let Some(mut img) = img_opt {
                        img.color = Color::srgb(1.0, 0.96, 0.86);
                    }
                }
                TitleAction::NewSaga => {
                    *bg = BackgroundColor(if ctx.confirm_reset {
                        COLOR_ACCENT_CRIMSON_HOVER
                    } else {
                        Color::srgba(0.42, 0.16, 0.20, 0.96)
                    });
                }
                TitleAction::ToggleLanguage | TitleAction::ToggleAudio => {
                    *bg = BackgroundColor(COLOR_ACCENT_TEAL);
                    if let Some(children) = children_opt {
                        for &child in children {
                            if let Ok(mut tc) = text_colors.get_mut(child) {
                                tc.0 = COLOR_TEXT_ON_ACCENT;
                            }
                        }
                    }
                }
                #[cfg(not(target_os = "android"))]
                TitleAction::ToggleFullscreen => {
                    *bg = BackgroundColor(COLOR_ACCENT_TEAL);
                    if let Some(children) = children_opt {
                        for &child in children {
                            if let Ok(mut tc) = text_colors.get_mut(child) {
                                tc.0 = COLOR_TEXT_ON_ACCENT;
                            }
                        }
                    }
                }
                #[cfg(target_arch = "wasm32")]
                TitleAction::EnterFullscreen(_) => {
                    *bg = BackgroundColor(COLOR_ACCENT_TEAL);
                    if let Some(children) = children_opt {
                        for &child in children {
                            if let Ok(mut tc) = text_colors.get_mut(child) {
                                tc.0 = COLOR_TEXT_ON_ACCENT;
                            }
                        }
                    }
                }
            },
            Interaction::None => match action {
                TitleAction::EnterFjord => {
                    *bg = BackgroundColor(Color::NONE);
                    if let Some(mut img) = img_opt {
                        img.color = Color::WHITE;
                    }
                }
                TitleAction::NewSaga => {
                    *bg = BackgroundColor(if ctx.confirm_reset {
                        COLOR_ACCENT_CRIMSON
                    } else {
                        Color::srgba(0.24, 0.12, 0.14, 0.92)
                    });
                }
                TitleAction::ToggleLanguage | TitleAction::ToggleAudio => {
                    *bg = BackgroundColor(Color::srgba(0.10, 0.14, 0.22, 0.90));
                    if let Some(children) = children_opt {
                        for &child in children {
                            if let Ok(mut tc) = text_colors.get_mut(child) {
                                tc.0 = COLOR_TEXT_PRIMARY;
                            }
                        }
                    }
                }
                #[cfg(not(target_os = "android"))]
                TitleAction::ToggleFullscreen => {
                    let idle_bg = if fs_now {
                        COLOR_ACCENT_TEAL
                    } else {
                        Color::srgba(0.10, 0.14, 0.22, 0.90)
                    };
                    *bg = BackgroundColor(idle_bg);
                    if let Some(children) = children_opt {
                        for &child in children {
                            if let Ok(mut tc) = text_colors.get_mut(child) {
                                tc.0 = title_util_text_color(idle_bg);
                            }
                        }
                    }
                }
                #[cfg(target_arch = "wasm32")]
                TitleAction::EnterFullscreen(_) => {
                    *bg = BackgroundColor(Color::srgba(0.10, 0.14, 0.22, 0.90));
                    if let Some(children) = children_opt {
                        for &child in children {
                            if let Ok(mut tc) = text_colors.get_mut(child) {
                                tc.0 = COLOR_TEXT_PRIMARY;
                            }
                        }
                    }
                }
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use std::path::PathBuf;
    use std::time::Duration;

    /// Long enough to be a deliberate second tap.
    const DELIBERATE_SECS: f32 = 0.7;
    /// The gap between the two taps of a double tap.
    const DOUBLE_TAP_SECS: f32 = 0.1;
    /// The gap between the taps of a burst: each is early, together they outlast the guard.
    const BURST_TAP_SECS: f32 = 0.25;
    /// How many taps follow the first one in a burst.
    const BURST_EXTRA_TAPS: usize = 3;

    /// Keeps the reset away from the player's save.
    struct SaveDir(PathBuf);

    impl SaveDir {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir()
                .join(format!("wyrdstone_title_test_{tag}_{}", std::process::id()));
            std::fs::create_dir_all(&path).expect("create temp dir");
            Self(path)
        }
    }

    impl Drop for SaveDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The title screen with a saga in progress.
    fn title_app(dir: &SaveDir) -> App {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<Assets<Font>>()
            .init_resource::<Assets<AudioSource>>()
            .init_resource::<Time>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Touches>()
            .init_resource::<UiScrollMemory>()
            .init_resource::<TitleArt>()
            .init_resource::<NextState<AppState>>()
            .insert_resource(SafeAreaInsets::default())
            .add_event::<WindowResized>();
        let mut ctx = GameContext::for_tests();
        ctx.save_path = Some(dir.0.join("save.json"));
        let hub = ctx.data.buildings[0].id.clone();
        ctx.city.building_tiers.insert(hub, 1);
        ctx.has_existing_save = true;
        let world = app.world_mut();
        world.insert_resource(ctx);
        world.spawn((Window::default(), PrimaryWindow));
        world
            .run_system_once(crate::audio::init_sound_bank)
            .expect("sounds build");
        world
            .run_system_once(crate::fjord_art::init_fjord_textures)
            .expect("paintings decode");
        world
            .run_system_once(crate::vfx_art::init_vfx_textures)
            .expect("effects build");
        world.run_system_once(setup_title_ui).expect("title opens");
        app.add_systems(Update, handle_title_buttons);
        frame(&mut app, 0.0);
        app
    }

    fn frame(app: &mut App, secs: f32) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(secs));
        app.update();
    }

    /// Presses New Saga `after` seconds from the last frame, then releases it.
    fn tap_new_saga(app: &mut App, after: f32) {
        let world = app.world_mut();
        let button = world
            .query::<(Entity, &TitleAction)>()
            .iter(world)
            .find(|(_, action)| matches!(action, TitleAction::NewSaga))
            .map(|(entity, _)| entity)
            .expect("the button is on screen");
        world.entity_mut(button).insert(Interaction::Pressed);
        frame(app, after);
        app.world_mut()
            .entity_mut(button)
            .insert(Interaction::Hovered);
        frame(app, 0.0);
    }

    fn press_escape(app: &mut App) {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.press(KeyCode::Escape);
        frame(app, 0.0);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset_all();
    }

    fn has_progress(app: &App) -> bool {
        !app.world()
            .resource::<GameContext>()
            .city
            .building_tiers
            .is_empty()
    }

    fn is_asking(app: &App) -> bool {
        app.world().resource::<GameContext>().confirm_reset
    }

    #[test]
    fn a_double_tap_on_new_saga_keeps_the_progress() {
        let dir = SaveDir::new("double_tap");
        let mut app = title_app(&dir);
        tap_new_saga(&mut app, 0.0);
        assert!(is_asking(&app));

        tap_new_saga(&mut app, DOUBLE_TAP_SECS);

        assert!(has_progress(&app));
        assert!(is_asking(&app));
    }

    #[test]
    fn a_later_tap_on_new_saga_resets_the_progress() {
        let dir = SaveDir::new("later_tap");
        let mut app = title_app(&dir);
        tap_new_saga(&mut app, 0.0);

        tap_new_saga(&mut app, DELIBERATE_SECS);

        assert!(!has_progress(&app));
        assert!(!is_asking(&app));
    }

    #[test]
    fn a_burst_of_taps_on_new_saga_keeps_the_progress() {
        let dir = SaveDir::new("burst");
        let mut app = title_app(&dir);
        tap_new_saga(&mut app, 0.0);

        for _ in 0..BURST_EXTRA_TAPS {
            tap_new_saga(&mut app, BURST_TAP_SECS);

            assert!(has_progress(&app));
            assert!(is_asking(&app));
        }
        tap_new_saga(&mut app, DELIBERATE_SECS);

        assert!(!has_progress(&app));
        assert!(!is_asking(&app));
    }

    #[test]
    fn escape_cancels_a_new_saga() {
        let dir = SaveDir::new("escape");
        let mut app = title_app(&dir);
        tap_new_saga(&mut app, 0.0);

        press_escape(&mut app);
        assert!(!is_asking(&app));
        tap_new_saga(&mut app, DELIBERATE_SECS);

        assert!(has_progress(&app));
        assert!(is_asking(&app));
    }

    #[test]
    fn a_new_saga_asked_again_is_guarded_again() {
        let dir = SaveDir::new("asked_again");
        let mut app = title_app(&dir);
        tap_new_saga(&mut app, 0.0);
        frame(&mut app, DELIBERATE_SECS);
        press_escape(&mut app);
        tap_new_saga(&mut app, 0.0);

        tap_new_saga(&mut app, DOUBLE_TAP_SECS);

        assert!(has_progress(&app));
        assert!(is_asking(&app));
    }

    fn is_drawn(app: &mut App, key: &str) -> bool {
        let line = app.world().resource::<GameContext>().data.i18n.t(key);
        let line = line.to_string();
        app.world_mut()
            .query::<&Text>()
            .iter(app.world())
            .any(|text| text.0 == line)
    }

    /// Draws the title again with the given notice pending.
    fn redraw_with_notice(app: &mut App, key: &str) {
        let world = app.world_mut();
        world
            .run_system_once(cleanup_title_ui)
            .expect("title closes");
        world.resource_mut::<GameContext>().status_notice_key = Some(key.to_string());
        world.run_system_once(setup_title_ui).expect("title opens");
    }

    #[test]
    fn the_title_leaves_the_other_tab_warning_to_the_web_build() {
        let dir = SaveDir::new("other_tab");
        let mut app = title_app(&dir);

        redraw_with_notice(&mut app, NOTICE_SAVE_OTHER_TAB);
        assert!(!is_drawn(&mut app, NOTICE_SAVE_OTHER_TAB));

        redraw_with_notice(&mut app, crate::state::NOTICE_SAVE_READ_ONLY);
        assert!(is_drawn(&mut app, crate::state::NOTICE_SAVE_READ_ONLY));
    }

    #[test]
    fn only_a_refused_save_is_still_told_after_the_title() {
        let dir = SaveDir::new("refused_save");
        let mut app = title_app(&dir);
        for (key, left) in [
            (NOTICE_SAVE_WRITE_FAILED, Some(NOTICE_SAVE_WRITE_FAILED)),
            (crate::state::NOTICE_SAVE_READ_ONLY, None),
        ] {
            let world = app.world_mut();
            world.resource_mut::<GameContext>().status_notice_key = Some(key.to_string());

            world
                .run_system_once(cleanup_title_ui)
                .expect("title closes");

            let ctx = world.resource::<GameContext>();
            assert_eq!(ctx.status_notice_key.as_deref(), left);
        }
    }

    #[test]
    fn title_utility_button_text_color_ensures_wcag_contrast_on_teal() {
        assert_eq!(
            title_util_text_color(COLOR_ACCENT_TEAL),
            COLOR_TEXT_ON_ACCENT
        );
        assert_eq!(
            title_util_text_color(Color::srgba(0.10, 0.14, 0.22, 0.90)),
            COLOR_TEXT_PRIMARY
        );
    }
}
