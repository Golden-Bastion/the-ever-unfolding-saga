//! Reusable Bevy presentation primitives for the graphical frontend.
//!
//! This module depends only on Bevy and the frontend-neutral semantic input
//! model. Gameplay systems remain responsible for translating authoritative game
//! state into presentation view models and interpreting semantic input events.

use bevy::ecs::system::SystemParam;
use bevy::input::keyboard::{Key, KeyboardInput, NativeKeyCode};
use bevy::input::mouse::MouseWheel;
use bevy::input::ButtonState;
use bevy::input_focus::{
    tab_navigation::{TabGroup, TabIndex},
    FocusCause, InputFocus,
};
use bevy::math::BVec2;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::text::{EditableText, Justify, LineBreak, TextCursorStyle, TextLayout};
use bevy::ui::widget::NodeImageMode;
use bevy::ui::{IgnoreScroll, Pressed, UiSystems, UiTransform};
use bevy::ui_widgets::{Activate, Button};
use bevy::window::PrimaryWindow;
use std::collections::{HashMap, HashSet};
#[cfg(target_os = "android")]
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex,
};

use crate::input::InputEvent;

pub const THEME_BACKGROUND: Color = Color::srgb(7.0 / 255.0, 7.0 / 255.0, 7.0 / 255.0);
pub const THEME_PANEL: Color = Color::srgb(16.0 / 255.0, 16.0 / 255.0, 16.0 / 255.0);
pub const THEME_PANEL_ALT: Color = Color::srgb(25.0 / 255.0, 25.0 / 255.0, 25.0 / 255.0);
pub const THEME_STONE: Color = Color::srgb(0.075, 0.073, 0.068);
pub const THEME_BRONZE: Color = Color::srgb(0.48, 0.39, 0.27);
pub const THEME_TEXT: Color = Color::srgb(0.9, 0.88, 0.82);
pub const THEME_MUTED: Color = Color::srgb(0.62, 0.6, 0.58);
pub const THEME_ACCENT: Color = Color::srgb(0.72, 0.62, 0.46);
pub const THEME_SURFACE: Color = Color::srgba(14.0 / 255.0, 14.0 / 255.0, 14.0 / 255.0, 0.82);
pub const THEME_SURFACE_STRONG: Color =
    Color::srgba(22.0 / 255.0, 22.0 / 255.0, 22.0 / 255.0, 0.96);
pub const THEME_OVERLAY: Color = Color::srgba(0.0, 0.0, 0.0, 0.82);
pub const THEME_OVERLAY_SOFT: Color = Color::srgba(0.0, 0.0, 0.0, 0.58);
pub const THEME_BLOOD: Color = Color::srgb(0.42, 0.035, 0.025);
pub const THEME_BLOOD_DARK: Color = Color::srgb(0.11, 0.012, 0.012);
pub const THEME_BORDER: Color = Color::srgba(0.35, 0.30, 0.24, 0.72);
pub const THEME_HOVER: Color = Color::srgba(0.20, 0.16, 0.12, 0.92);
pub const THEME_PRESSED: Color = Color::srgba(0.30, 0.24, 0.17, 0.96);
pub const THEME_SELECTED: Color = Color::srgba(0.16, 0.13, 0.10, 0.90);
pub const THEME_SKY_DAY: Color = Color::srgb(0.19, 0.25, 0.32);
pub const THEME_SKY_DAWN: Color = Color::srgb(0.38, 0.19, 0.17);
pub const THEME_SKY_DUSK: Color = Color::srgb(0.32, 0.13, 0.14);
pub const THEME_SKY_NIGHT: Color = Color::srgb(0.08, 0.045, 0.085);
pub const THEME_SKY_HORIZON_WARM: Color = Color::srgba(0.48, 0.15, 0.075, 0.56);

pub const UI_TOUCH_TARGET_PX: f32 = 48.0;
pub const UI_COMPACT_GAP_VMIN: f32 = 1.111;
pub const UI_SURFACE_PADDING_VMIN: f32 = 1.667;
pub const UI_ACTION_PADDING_HORIZONTAL_VMIN: f32 = 1.944;
pub const UI_ACTION_PADDING_VERTICAL_VMIN: f32 = 0.833;
pub const UI_ACTION_MAX_WIDTH_PX: f32 = 520.0;
const UI_ACTION_BUTTON_MIN_WIDTH_PX: f32 = 196.0;
pub(crate) const UI_START_MENU_ACTION_MIN_WIDTH_PX: f32 = 240.0;

#[derive(Component)]
pub struct UiSurface;

#[derive(Component)]
pub struct UiOverlayRoot;

#[derive(Component)]
pub struct UiActionButton;

#[derive(Component)]
struct UiActionButtonGroup;

/// Intrinsic-width stack inside a width-bounded shared action group.
#[derive(Component)]
struct UiActionButtonStack;

#[derive(Component)]
struct UiStackedActionButton;

#[derive(Component)]
pub struct UiMenuButton;

#[derive(Component)]
pub struct UiContextMessage;

#[derive(Component)]
pub struct UiStyledButton;

/// Current animated colours for a shared action button.
#[derive(Component, Debug, Clone, Copy)]
struct UiButtonVisualState {
    border: Color,
    background: Color,
}

/// Keeps map destinations visually distinct from ordinary menu actions while
/// preserving standard pointer and selection feedback.
#[derive(Component)]
pub(crate) struct UiWarmButton;

/// Marks a destructive action whose idle, hover, selected, and pressed states
/// use the shared danger palette.
#[derive(Component)]
pub(crate) struct UiDangerButton;

/// Marks the root of a reusable modal confirmation overlay.
#[derive(Component)]
pub(crate) struct UiConfirmationDialog;

/// Marks a button whose activation is resolved by a custom gesture controller.
/// The normal Bevy UI activation observer ignores these buttons; the owner must
/// emit UiButtonActivation after it has distinguished a tap from a drag gesture.
#[derive(Component)]
pub(crate) struct UiManualActivation;

#[derive(Component)]
pub struct UiSelected;

/// Marks interactive nodes whose minimum hit area must remain 48 logical pixels
/// on Android, independent of the user's visual UI scale.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UiTouchTargetShape {
    MinimumHeight,
    MinimumBounds { width: u16, height: u16 },
    Square,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct UiTabButton {
    pub(crate) index: usize,
}

#[derive(Component)]
pub(crate) struct UiTabContent;

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct UiHealthGauge {
    pub current: i32,
    pub maximum: i32,
}

#[derive(Component)]
struct UiHealthGaugeFill;

#[derive(Component)]
pub struct BevyScreenRoot;

#[derive(Component)]
pub struct ChoiceButton {
    pub index: usize,
}

#[derive(Component)]
pub struct TextContent;

#[derive(Component)]
pub(crate) struct TouchScrollablePanel;

#[derive(Component, Clone, Copy)]
struct UiGothicScrollbarTrack {
    panel: Entity,
    thumb: Entity,
}

#[derive(Component, Clone, Copy)]
struct UiGothicScrollbarThumb {
    track: Entity,
}

#[derive(Component)]
pub(crate) struct LifecycleTextField {
    pub(crate) index: usize,
}

#[derive(Component)]
struct ContextualConsoleInput;

#[derive(Component)]
struct ContextualConsoleTab;

#[derive(Resource, Default, Debug)]
pub(crate) struct ConsoleTextInputFocus {
    pub(crate) active: bool,
    suppress_next_back: bool,
}

#[cfg(target_os = "android")]
static ANDROID_BACK_REQUESTED: AtomicBool = AtomicBool::new(false);

#[cfg(target_os = "android")]
static ANDROID_TEXT_INPUT_EVENTS: Mutex<Vec<(u8, AndroidTextInputEvent)>> = Mutex::new(Vec::new());

#[cfg(target_os = "android")]
#[derive(Debug)]
pub(crate) enum AndroidTextInputEvent {
    Changed(String),
    Submitted,
    Dismissed,
}

#[cfg(target_os = "android")]
fn queue_android_text_input_event(target: i32, event: AndroidTextInputEvent) {
    let Ok(target) = u8::try_from(target) else {
        return;
    };
    if target > 1 {
        return;
    }

    if let Ok(mut events) = ANDROID_TEXT_INPUT_EVENTS.lock() {
        events.push((target, event));
    }
}

#[cfg(target_os = "android")]
pub(crate) fn android_take_text_input_events(target: u8) -> Vec<AndroidTextInputEvent> {
    let Ok(mut events) = ANDROID_TEXT_INPUT_EVENTS.lock() else {
        return Vec::new();
    };

    let mut selected = Vec::new();
    let mut retained = Vec::with_capacity(events.len());
    for (event_target, event) in events.drain(..) {
        if event_target == target {
            selected.push(event);
        } else {
            retained.push((event_target, event));
        }
    }
    *events = retained;
    selected
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_rightward_everunfoldingsaga_MainActivity_nativeBackNavigation(
    _env: jni::EnvUnowned<'_>,
    _class: jni::objects::JClass<'_>,
) {
    ANDROID_BACK_REQUESTED.store(true, Ordering::Release);
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_rightward_everunfoldingsaga_MainActivity_nativeAndroidTextInputChanged(
    mut env: jni::EnvUnowned<'_>,
    _class: jni::objects::JClass<'_>,
    target: i32,
    text: jni::objects::JString<'_>,
) {
    match env
        .with_env(|env| -> jni::errors::Result<()> {
            let text = text.try_to_string(env)?;
            queue_android_text_input_event(target, AndroidTextInputEvent::Changed(text));
            Ok(())
        })
        .into_outcome()
    {
        jni::Outcome::Ok(()) => {}
        jni::Outcome::Err(error) => {
            bevy::log::warn!("Could not decode Android text input: {error}");
        }
        jni::Outcome::Panic(_) => {
            bevy::log::warn!("Android text input JNI callback panicked");
        }
    }
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_rightward_everunfoldingsaga_MainActivity_nativeAndroidTextInputSubmitted(
    _env: jni::EnvUnowned<'_>,
    _class: jni::objects::JClass<'_>,
    target: i32,
) {
    queue_android_text_input_event(target, AndroidTextInputEvent::Submitted);
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_rightward_everunfoldingsaga_MainActivity_nativeAndroidTextInputDismissed(
    _env: jni::EnvUnowned<'_>,
    _class: jni::objects::JClass<'_>,
    target: i32,
) {
    queue_android_text_input_event(target, AndroidTextInputEvent::Dismissed);
}

const TOUCH_SCROLL_THRESHOLD_PX: f32 = 12.0;

fn touch_scroll_dragged(start: Vec2, current: Vec2) -> bool {
    current.distance(start) > TOUCH_SCROLL_THRESHOLD_PX
}

#[derive(Clone, Copy, Debug)]
struct ActiveTouchScroll {
    id: u64,
    panel: Entity,
    start: Vec2,
    last: Vec2,
    button: Option<Entity>,
    dragging: bool,
}

#[derive(Resource, Default, Debug)]
struct TouchScrollState {
    active: Option<ActiveTouchScroll>,
}

#[derive(Clone, Copy, Debug)]
struct ActiveGothicScrollbarDrag {
    panel: Entity,
    track: Entity,
    thumb: Entity,
    start_y: f32,
    start_scroll_y: f32,
}

#[derive(Resource, Default, Debug)]
struct GothicScrollbarDragState {
    touch: Option<(u64, ActiveGothicScrollbarDrag)>,
    mouse: Option<ActiveGothicScrollbarDrag>,
}

#[derive(Default)]
struct ScrollPositionSnapshot {
    panel_entities: Vec<Entity>,
    positions: Vec<Vec2>,
}

#[derive(Resource, Default)]
struct ScrollPositionMemory {
    screens: HashMap<ScreenId, ScrollPositionSnapshot>,
}

fn restore_cached_scroll_positions(cached: &[Vec2], current: &mut [Vec2]) {
    for (current, cached) in current.iter_mut().zip(cached) {
        *current = *cached;
    }
}

impl TouchScrollState {
    fn should_suppress_activation(&self, button: Entity, touches: &Touches) -> bool {
        let Some(active) = self.active else {
            return false;
        };
        if active.button != Some(button) {
            return false;
        }
        if active.dragging {
            return true;
        }

        let current_position = touches
            .iter()
            .find(|touch| touch.id() == active.id)
            .map(|touch| touch.position())
            .or_else(|| {
                touches
                    .iter_just_released()
                    .find(|touch| touch.id() == active.id)
                    .map(|touch| touch.position())
            });
        current_position.is_some_and(|position| touch_scroll_dragged(active.start, position))
    }
}

#[derive(Message, Debug, Clone, Copy)]
pub(crate) struct UiButtonActivation(pub(crate) Entity);

#[derive(Resource, Default)]
pub struct SemanticInputQueue(pub Vec<InputEvent>);

#[derive(Resource, Default)]
pub struct GameplayInputQueue(pub Vec<InputEvent>);

pub(crate) fn physical_touch_position(position: Vec2, scale_factor: f32) -> Vec2 {
    position * scale_factor
}

#[cfg(target_os = "android")]
pub(crate) fn android_set_text_input_target(target: Option<u8>, text: &str) {
    if let Ok(mut events) = ANDROID_TEXT_INPUT_EVENTS.lock() {
        events.clear();
    }

    let Some(app) = bevy::android::ANDROID_APP.get().cloned() else {
        bevy::log::warn!(
            "Could not set Android text input target: Android app handle is unavailable"
        );
        return;
    };

    let java_target = target.map(i32::from).unwrap_or(-1);
    let text = text.to_owned();
    let java_app = app.clone();
    app.run_on_java_main_thread(Box::new(move || {
        let vm = unsafe { jni::JavaVM::from_raw(java_app.vm_as_ptr().cast()) };
        if let Err(error) = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let raw_activity = java_app.activity_as_ptr() as jni::sys::jobject;
            let activity = unsafe {
                env.as_cast_raw::<jni::refs::Global<jni::objects::JObject>>(&raw_activity)?
            };
            let value = env.new_string(&text)?;
            env.call_method(
                activity.as_ref(),
                jni::jni_str!("setAndroidTextInput"),
                jni::jni_sig!("(ILjava/lang/String;)V"),
                &[jni::JValue::from(java_target), jni::JValue::from(&value)],
            )?;
            Ok(())
        }) {
            bevy::log::warn!("Could not update Android native text input: {error}");
        }
    }));
}

#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct NavigationState {
    pub current_screen: Option<ScreenId>,
    pub return_screen: Option<ScreenId>,
    pub selected: usize,
}

impl NavigationState {
    /// Open a dedicated screen while retaining the screen that invoked it.
    pub(crate) fn open_screen(&mut self, screen: ScreenId) {
        self.return_screen = self.current_screen.filter(|current| *current != screen);
        self.current_screen = Some(screen);
        self.selected = 0;
    }

    /// Restore the invoking screen, or use the supplied fallback when none exists.
    pub(crate) fn return_to_previous_screen(&mut self, fallback: ScreenId) -> ScreenId {
        let screen = self.return_screen.take().unwrap_or(fallback);
        self.current_screen = Some(screen);
        self.selected = 0;
        screen
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScreenId {
    Lifecycle,
    DeveloperTools,
    CharacterLab,
    WorldLab,
    WorldLabEditor,
    WorldLabFixtures,
    BenchmarkLab,
    Character,
    Meditation,
    Talk,
    Conversation,
    RemainsResult,
    SpatialExploration,
    Combat,
    Console,
    Options,
    Feedback,
}

pub(crate) fn menu_button_screen_active(screen: Option<ScreenId>) -> bool {
    screen == Some(ScreenId::SpatialExploration)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PresentationTransitionPhase {
    Exiting,
    Finished,
}

/// A short exit transition for contextual overlays. Screen and overlay entry is immediate.
#[derive(Component, Debug, Clone, Copy)]
pub(crate) struct PresentationTransition {
    phase: PresentationTransitionPhase,
    elapsed: f32,
    duration: f32,
    start_scale: f32,
    end_scale: f32,
}

impl PresentationTransition {
    pub(crate) fn begin_exit(&mut self, current_scale: f32) {
        if matches!(
            self.phase,
            PresentationTransitionPhase::Exiting | PresentationTransitionPhase::Finished
        ) {
            return;
        }
        self.phase = PresentationTransitionPhase::Exiting;
        self.elapsed = 0.0;
        self.duration = 0.16;
        self.start_scale = current_scale;
        self.end_scale = 0.96;
    }

    pub(crate) fn is_finished(&self) -> bool {
        self.phase == PresentationTransitionPhase::Finished
    }
}

fn presentation_transition_scale(start: f32, end: f32, progress: f32) -> f32 {
    let progress = progress.clamp(0.0, 1.0);
    let eased = progress * progress * (3.0 - 2.0 * progress);
    start + (end - start) * eased
}

pub(crate) fn update_presentation_transitions(
    time: Res<Time>,
    mut transitions: Query<(&mut PresentationTransition, &mut UiTransform)>,
) {
    for (mut transition, mut transform) in &mut transitions {
        if transition.phase == PresentationTransitionPhase::Finished {
            continue;
        }
        transition.elapsed += time.delta_secs();
        let progress = (transition.elapsed / transition.duration.max(f32::EPSILON)).clamp(0.0, 1.0);
        transform.scale = Vec2::splat(presentation_transition_scale(
            transition.start_scale,
            transition.end_scale,
            progress,
        ));
        if progress >= 1.0 {
            transition.phase = PresentationTransitionPhase::Finished;
        }
    }
}

fn screen_padding() -> Val {
    responsive_vmin(3.333)
}

fn screen_gap() -> Val {
    responsive_vmin(2.222)
}

fn panel_padding() -> Val {
    responsive_vmin(2.222)
}

fn panel_gap() -> Val {
    responsive_vmin(1.389)
}

/// Converts a viewport-minimum percentage into an Em value. Non-text UI nodes
/// receive a shared EmSize from ui_settings, allowing the user UI scale to
/// scale responsive layout spacing without coupling it to the font-size setting.
pub(crate) fn responsive_vmin(percent: f32) -> Val {
    em(percent / 2.778)
}

fn title_font_size() -> FontSize {
    FontSize::Rem(1.8)
}

fn screen_detail_font_size() -> FontSize {
    FontSize::Rem(0.72)
}

fn label_font_size() -> FontSize {
    FontSize::Rem(1.0)
}

pub(crate) fn muted_font_size() -> FontSize {
    FontSize::Rem(0.9)
}

pub fn install(app: &mut App) {
    app.add_systems(Update, update_presentation_transitions);
    app.add_message::<UiButtonActivation>()
        .add_observer(queue_button_activation)
        .init_resource::<SemanticInputQueue>()
        .init_resource::<GameplayInputQueue>()
        .init_resource::<NavigationState>()
        .init_resource::<ConsoleTextInputFocus>()
        .init_resource::<TouchScrollState>()
        .init_resource::<GothicScrollbarDragState>()
        .init_resource::<ScrollPositionMemory>()
        .init_resource::<UiIconAssets>()
        .init_resource::<UiGothicAssets>()
        .add_systems(PreUpdate, capture_scroll_positions)
        .add_systems(
            PreUpdate,
            process_ime_events
                .after(bevy::input::InputSystems)
                .after(bevy::ui_widgets::ImeSystems::HandleEvents)
                .after(bevy::ui_widgets::ImeSystems::ToggleWindowIMEInput),
        )
        .add_systems(Update, keyboard_to_semantic_input)
        .add_systems(Update, mouse_to_semantic_input)
        .add_systems(Update, choice_button_input)
        .add_systems(Update, contextual_touch_input)
        .add_systems(PostUpdate, sync_ui_health_gauges)
        .add_systems(PostUpdate, sync_action_button_selection)
        .add_systems(
            PostUpdate,
            sync_ui_button_visuals.after(sync_action_button_selection),
        )
        .add_systems(Update, gothic_scrollbar_pointer_input.before(touch_scroll))
        .add_systems(Update, touch_scroll)
        .add_systems(
            PostUpdate,
            mount_gothic_scrollbars.before(UiSystems::Layout),
        )
        .add_systems(PostUpdate, resolve_ui_icons)
        .add_systems(
            PostUpdate,
            resolve_ui_gothic_assets
                .after(resolve_ui_icons)
                .after(mount_gothic_scrollbars)
                .before(UiSystems::Layout),
        )
        .add_systems(PostUpdate, sync_gothic_scrollbars.after(UiSystems::Layout))
        .add_systems(
            PostUpdate,
            resolve_ui_gothic_font
                .after(resolve_ui_gothic_assets)
                .before(UiSystems::Layout),
        )
        .add_systems(
            PostUpdate,
            apply_gothic_ui_font
                .after(resolve_ui_gothic_font)
                .before(UiSystems::Layout),
        )
        .add_systems(
            PostUpdate,
            resolve_ui_gothic_dividers.after(resolve_ui_gothic_assets),
        )
        .add_systems(
            PostUpdate,
            resolve_ui_gothic_compact_panels.after(resolve_ui_gothic_assets),
        )
        .add_systems(
            PostUpdate,
            organize_action_button_groups.before(UiSystems::Layout),
        )
        .add_systems(
            PostUpdate,
            restore_rebuilt_scroll_positions
                .after(organize_action_button_groups)
                .before(UiSystems::Layout),
        )
        .add_systems(PostUpdate, sync_ime_window)
        .add_systems(PostUpdate, sync_lifecycle_field_visuals);

    #[cfg(target_os = "android")]
    app.add_systems(Update, android_back_to_semantic_input);
}

pub fn spawn_screen(commands: &mut Commands, title: impl Into<String>) -> Entity {
    commands
        .spawn((
            BevyScreenRoot,
            Node {
                width: percent(100),
                height: percent(100),
                min_width: px(0),
                min_height: px(0),
                padding: UiRect::all(screen_padding()),
                flex_direction: FlexDirection::Column,
                row_gap: screen_gap(),
                ..default()
            },
            BackgroundColor(THEME_BACKGROUND),
            children![(
                Text::new(title.into()),
                TextContent,
                UiTextHeading,
                TextFont::from_font_size(title_font_size()),
                TextColor(THEME_TEXT),
            )],
        ))
        .id()
}

fn screen_header_row_node() -> Node {
    Node {
        width: percent(100),
        min_width: px(0),
        flex_direction: FlexDirection::Row,
        flex_wrap: FlexWrap::NoWrap,
        column_gap: responsive_compact_gap(),
        row_gap: px(2),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::SpaceBetween,
        ..default()
    }
}

/// Creates a screen root with a secondary detail aligned to the right of its title.
pub fn spawn_screen_with_right_detail(
    commands: &mut Commands,
    title: impl Into<String>,
    detail: impl Into<String>,
) -> Entity {
    commands
        .spawn((
            BevyScreenRoot,
            Node {
                width: percent(100),
                height: percent(100),
                min_width: px(0),
                min_height: px(0),
                padding: UiRect::all(screen_padding()),
                flex_direction: FlexDirection::Column,
                row_gap: screen_gap(),
                ..default()
            },
            BackgroundColor(THEME_BACKGROUND),
            children![(
                screen_header_row_node(),
                children![
                    (
                        Text::new(title.into()),
                        Node {
                            min_width: px(0),
                            flex_grow: 1.0,
                            flex_shrink: 1.0,
                            ..default()
                        },
                        TextLayout::new(Justify::Left, LineBreak::WordOrCharacter),
                        TextContent,
                        UiTextHeading,
                        TextFont::from_font_size(title_font_size()),
                        TextColor(THEME_TEXT),
                    ),
                    (
                        Text::new(detail.into()),
                        Node {
                            min_width: px(0),
                            max_width: percent(40),
                            flex_shrink: 0.0,
                            ..default()
                        },
                        // Keep the version on one line even when the title row gets tight.
                        TextLayout::no_wrap(),
                        TextContent,
                        TextFont::from_font_size(screen_detail_font_size()),
                        TextColor(THEME_MUTED),
                    ),
                ],
            )],
        ))
        .id()
}

pub fn spawn_panel(commands: &mut Commands, parent: Entity) -> Entity {
    let panel = commands
        .spawn((
            TouchScrollablePanel,
            TabGroup::modal(),
            Node {
                width: percent(100),
                min_width: px(0),
                min_height: px(0),
                flex_grow: 1.0,
                flex_shrink: 1.0,
                padding: UiRect::all(panel_padding()),
                flex_direction: FlexDirection::Column,
                row_gap: panel_gap(),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(4)),
                overflow: Overflow::scroll(),
                scrollbar_width: UI_GOTHIC_SCROLLBAR_TRACK_WIDTH_PX,
                ..default()
            },
            UiSurface,
            BorderColor::all(THEME_BORDER),
            BackgroundColor(THEME_PANEL),
        ))
        .id();
    commands.entity(parent).add_child(panel);
    panel
}

fn fixed_panel_node() -> Node {
    Node {
        width: percent(100),
        min_width: px(0),
        min_height: px(0),
        flex_grow: 1.0,
        flex_shrink: 1.0,
        padding: UiRect::all(responsive_vmin(7.0)),
        flex_direction: FlexDirection::Column,
        row_gap: panel_gap(),
        border: UiRect::all(px(1)),
        border_radius: BorderRadius::all(px(4)),
        overflow: Overflow::clip(),
        ..default()
    }
}

/// Applies one of the reusable nine-sliced compact Gothic panel frames to an existing UI surface.
pub fn apply_gothic_compact_panel(
    commands: &mut Commands,
    panel: Entity,
    style: GothicCompactPanelStyle,
) {
    commands.entity(panel).insert(UiGothicCompactPanel(style));
}

/// Adds a centered Gothic divider while preserving the selected artwork's aspect ratio.
pub fn spawn_gothic_divider(
    commands: &mut Commands,
    parent: Entity,
    style: GothicDividerStyle,
) -> Entity {
    let (width, max_width, aspect_ratio) = match style {
        GothicDividerStyle::Ornate => (percent(65), 360.0, 420.0 / 87.0),
        GothicDividerStyle::Plain => (percent(40), 180.0, 420.0 / 85.0),
        GothicDividerStyle::Crest => (percent(45), 280.0, 442.0 / 159.0),
        GothicDividerStyle::Arrow => (percent(65), 400.0, 467.0 / 85.0),
        GothicDividerStyle::VerticalLeft | GothicDividerStyle::VerticalRight => {
            (percent(7), 24.0, 24.0 / 220.0)
        }
    };
    let divider = commands
        .spawn((
            UiGothicDivider(style),
            Node {
                width,
                max_width: px(max_width),
                aspect_ratio: Some(aspect_ratio),
                align_self: AlignSelf::Center,
                flex_shrink: 0.0,
                ..default()
            },
        ))
        .id();
    commands.entity(parent).add_child(divider);
    divider
}

/// Adds the full Gothic crest as an overlay crown at the top edge of a panel frame.
///
/// The ornament is absolutely positioned, so it does not participate in the
/// panel's content layout or reduce the available space for tabs and lists.
pub fn spawn_gothic_panel_crown(commands: &mut Commands, parent: Entity) -> Entity {
    let crown = commands
        .spawn((
            UiGothicDivider(GothicDividerStyle::Crest),
            Node {
                position_type: PositionType::Absolute,
                top: responsive_vmin(-9.5),
                width: percent(45),
                max_width: px(280),
                aspect_ratio: Some(442.0 / 159.0),
                align_self: AlignSelf::Center,
                flex_shrink: 0.0,
                ..default()
            },
        ))
        .id();
    commands.entity(parent).add_child(crown);
    crown
}

/// Creates a fixed screen panel; only its dedicated list child should scroll.
pub fn spawn_fixed_panel(commands: &mut Commands, parent: Entity) -> Entity {
    let panel = commands
        .spawn((
            TabGroup::modal(),
            fixed_panel_node(),
            UiSurface,
            BorderColor::all(THEME_BRONZE),
            BackgroundColor(THEME_STONE),
        ))
        .id();
    let corners = [
        commands
            .spawn((
                UiGothicCorner {
                    right: false,
                    flip_y: false,
                },
                Node {
                    width: px(42),
                    height: px(48),
                    position_type: PositionType::Absolute,
                    left: px(0),
                    top: px(0),
                    ..default()
                },
            ))
            .id(),
        commands
            .spawn((
                UiGothicCorner {
                    right: true,
                    flip_y: false,
                },
                Node {
                    width: px(42),
                    height: px(48),
                    position_type: PositionType::Absolute,
                    right: px(0),
                    top: px(0),
                    ..default()
                },
            ))
            .id(),
        commands
            .spawn((
                UiGothicCorner {
                    right: false,
                    flip_y: true,
                },
                Node {
                    width: px(42),
                    height: px(48),
                    position_type: PositionType::Absolute,
                    left: px(0),
                    bottom: px(0),
                    ..default()
                },
            ))
            .id(),
        commands
            .spawn((
                UiGothicCorner {
                    right: true,
                    flip_y: true,
                },
                Node {
                    width: px(42),
                    height: px(48),
                    position_type: PositionType::Absolute,
                    right: px(0),
                    bottom: px(0),
                    ..default()
                },
            ))
            .id(),
    ];
    commands.entity(panel).add_children(&corners);
    commands.entity(parent).add_child(panel);
    panel
}

fn scrollable_list_node() -> Node {
    Node {
        width: percent(100),
        min_width: px(0),
        min_height: px(0),
        flex_grow: 1.0,
        flex_shrink: 1.0,
        flex_direction: FlexDirection::Column,
        row_gap: panel_gap(),
        overflow: Overflow::scroll(),
        scrollbar_width: UI_GOTHIC_SCROLLBAR_TRACK_WIDTH_PX,
        ..default()
    }
}

/// Creates a stable tab-content host. Individual tabs can replace its children
/// without rebuilding the screen frame, tab strip, or surrounding controls.
fn tab_content_node() -> Node {
    Node {
        width: percent(100),
        min_width: px(0),
        min_height: px(0),
        flex_grow: 1.0,
        flex_shrink: 1.0,
        flex_direction: FlexDirection::Column,
        row_gap: panel_gap(),
        overflow: Overflow::clip(),
        ..default()
    }
}

pub(crate) fn spawn_tab_content(commands: &mut Commands, parent: Entity) -> Entity {
    let content = commands.spawn((UiTabContent, tab_content_node())).id();
    commands.entity(parent).add_child(content);
    content
}

/// Removes the current children of a stable content host without replacing
/// the host entity or any state attached to it (for example, ScrollPosition).
pub(crate) fn clear_content_host(
    commands: &mut Commands,
    content: Entity,
    children: &Query<&Children>,
) {
    if let Ok(current_children) = children.get(content) {
        for child in current_children.iter() {
            commands.entity(child).despawn();
        }
    }
}

/// Backwards-compatible tab-specific name for the shared content-host operation.
pub(crate) fn clear_tab_content(
    commands: &mut Commands,
    content: Entity,
    children: &Query<&Children>,
) {
    clear_content_host(commands, content, children);
}

/// Creates the only scrolling region inside a fixed Options-style panel.
pub fn spawn_scrollable_list(commands: &mut Commands, parent: Entity) -> Entity {
    let list = commands
        .spawn((TouchScrollablePanel, scrollable_list_node()))
        .id();
    commands.entity(parent).add_child(list);
    list
}

fn option_footer_node() -> Node {
    Node {
        width: percent(100),
        min_width: px(0),
        min_height: touch_target_size(),
        flex_direction: FlexDirection::Row,
        flex_wrap: FlexWrap::Wrap,
        column_gap: responsive_compact_gap(),
        row_gap: responsive_compact_gap(),
        justify_content: JustifyContent::End,
        align_items: AlignItems::Center,
        flex_shrink: 0.0,
        padding: UiRect::top(responsive_compact_gap()),
        ..default()
    }
}

/// Creates a non-scrolling footer below the option list.
pub fn spawn_option_footer(commands: &mut Commands, parent: Entity) -> Entity {
    let footer = commands.spawn(option_footer_node()).id();
    commands.entity(parent).add_child(footer);
    footer
}

/// Creates the shared, themed tab strip used by multi-section screens.
pub fn spawn_tab_strip(
    commands: &mut Commands,
    parent: Entity,
    labels: &[&str],
    selected: usize,
) -> Entity {
    let tab_strip = commands
        .spawn(Node {
            width: percent(100),
            min_width: px(0),
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: responsive_compact_gap(),
            row_gap: px(4),
            flex_shrink: 0.0,
            ..default()
        })
        .id();
    commands.entity(parent).add_child(tab_strip);
    commands.entity(tab_strip).with_children(|tabs| {
        for (index, label) in labels.iter().enumerate() {
            let mut tab = tabs.spawn((
                Button,
                Hovered::default(),
                UiTouchTargetShape::MinimumHeight,
                ChoiceButton { index },
                UiTabButton { index },
                UiStyledButton,
                Node {
                    width: Val::Auto,
                    min_width: px(100),
                    min_height: touch_target_size(),
                    padding: UiRect::axes(responsive_surface_padding(), px(6)),
                    border: UiRect::all(px(1)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    flex_shrink: 0.0,
                    ..default()
                },
                BorderColor::all(THEME_BORDER),
                BackgroundColor(THEME_SURFACE),
                children![(
                    Text::new(*label),
                    TextContent,
                    TextFont::from_font_size(muted_font_size()),
                    TextColor(THEME_TEXT),
                )],
            ));
            if selected == index {
                tab.insert(UiSelected);
            }
        }
    });
    tab_strip
}

pub(crate) fn update_tab_strip_selection(
    commands: &mut Commands,
    tabs: &Query<(Entity, &UiTabButton)>,
    selected: usize,
) {
    for (entity, tab) in tabs {
        if tab.index == selected {
            commands.entity(entity).insert(UiSelected);
        } else {
            commands.entity(entity).remove::<UiSelected>();
        }
    }
}

fn standalone_label_node() -> Node {
    Node {
        width: percent(100),
        min_width: px(0),
        max_width: percent(100),
        flex_shrink: 0.0,
        ..default()
    }
}

pub fn spawn_label(commands: &mut Commands, parent: Entity, text: impl Into<String>) -> Entity {
    let label = commands
        .spawn((
            Text::new(text.into()),
            standalone_label_node(),
            TextLayout::new(Justify::Left, LineBreak::WordOrCharacter),
            TextContent,
            TextFont::from_font_size(label_font_size()),
            TextColor(THEME_TEXT),
        ))
        .id();
    commands.entity(parent).add_child(label);
    label
}

pub fn spawn_muted_label(
    commands: &mut Commands,
    parent: Entity,
    text: impl Into<String>,
) -> Entity {
    let label = commands
        .spawn((
            Text::new(text.into()),
            standalone_label_node(),
            TextLayout::new(Justify::Left, LineBreak::WordOrCharacter),
            TextContent,
            TextFont::from_font_size(muted_font_size()),
            TextColor(THEME_MUTED),
        ))
        .id();
    commands.entity(parent).add_child(label);
    label
}

pub fn spawn_text_input_field(
    commands: &mut Commands,
    parent: Entity,
    index: usize,
    label: impl Into<String>,
    value: impl Into<String>,
    selected: bool,
) -> Entity {
    let label = label.into();
    let value = value.into();
    let row = commands
        .spawn(Node {
            width: percent(100),
            min_width: px(0),
            min_height: px(48),
            flex_direction: FlexDirection::Row,
            column_gap: responsive_vmin(1.389),
            align_items: AlignItems::Center,
            ..default()
        })
        .id();

    let label_entity = commands
        .spawn((
            Text::new(format!("{label}:")),
            Node {
                width: percent(25),
                min_width: px(0),
                ..default()
            },
            TextContent,
            TextFont::from_font_size(label_font_size()),
            TextColor(THEME_TEXT),
        ))
        .id();

    let field = commands
        .spawn((
            Button,
            Hovered::default(),
            UiTouchTargetShape::MinimumHeight,
            LifecycleTextField { index },
            EditableText::new(&value),
            TextCursorStyle::default(),
            TextLayout::no_wrap(),
            TabIndex(index as i32),
            Node {
                width: percent(75),
                min_width: px(0),
                min_height: px(48),
                padding: UiRect::axes(responsive_vmin(1.389), responsive_vmin(0.833)),
                align_items: AlignItems::Center,
                border: UiRect::all(px(1)),
                ..default()
            },
            BorderColor::all(if selected { THEME_ACCENT } else { THEME_MUTED }),
            BackgroundColor(THEME_PANEL_ALT),
            TextFont::from_font_size(label_font_size()),
            TextColor(THEME_TEXT),
        ))
        .id();

    commands.entity(row).add_child(label_entity);
    commands.entity(row).add_child(field);
    commands.entity(parent).add_child(row);
    field
}

pub(crate) fn spawn_console_input_row(
    commands: &mut Commands,
    parent: Entity,
    text: impl Into<String>,
) -> Entity {
    let row = commands
        .spawn(Node {
            width: percent(100),
            min_width: px(0),
            flex_direction: FlexDirection::Row,
            column_gap: responsive_vmin(1.111),
            align_items: AlignItems::Center,
            ..default()
        })
        .id();

    let input = commands
        .spawn((
            Button,
            Hovered::default(),
            UiTouchTargetShape::MinimumHeight,
            ContextualConsoleInput,
            Text::new(text.into()),
            Node {
                width: percent(84),
                min_width: px(0),
                max_width: percent(100),
                min_height: px(48),
                flex_grow: 1.0,
                flex_shrink: 1.0,
                padding: UiRect::axes(responsive_vmin(1.389), responsive_vmin(0.833)),
                border: UiRect::all(px(1)),
                align_items: AlignItems::Center,
                ..default()
            },
            TextLayout::new(Justify::Left, LineBreak::WordOrCharacter),
            TextContent,
            TextFont::from_font_size(label_font_size()),
            TextColor(THEME_TEXT),
            BorderColor::all(THEME_ACCENT),
            BackgroundColor(THEME_PANEL_ALT),
        ))
        .id();

    let tab = commands
        .spawn((
            Button,
            Hovered::default(),
            UiTouchTargetShape::MinimumHeight,
            ContextualConsoleTab,
            Node {
                width: px(64),
                min_width: px(64),
                min_height: px(48),
                padding: UiRect::axes(px(10), px(6)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border: UiRect::all(px(1)),
                ..default()
            },
            BorderColor::all(THEME_ACCENT),
            BackgroundColor(THEME_PANEL_ALT),
            children![(
                Text::new("Tab"),
                TextContent,
                TextFont::from_font_size(muted_font_size()),
                TextColor(THEME_TEXT),
            )],
        ))
        .id();

    commands.entity(row).add_child(input);
    commands.entity(row).add_child(tab);
    commands.entity(parent).add_child(row);
    input
}

pub fn responsive_compact_gap() -> Val {
    responsive_vmin(UI_COMPACT_GAP_VMIN)
}

pub fn responsive_surface_padding() -> Val {
    responsive_vmin(UI_SURFACE_PADDING_VMIN)
}

pub fn touch_target_size() -> Val {
    px(UI_TOUCH_TARGET_PX)
}

pub fn spawn_overlay(commands: &mut Commands, parent: Entity) -> Entity {
    let overlay = commands
        .spawn((
            UiOverlayRoot,
            TabGroup::modal(),
            Node {
                width: percent(100),
                height: percent(100),
                min_width: px(0),
                min_height: px(0),
                position_type: PositionType::Absolute,
                left: px(0),
                right: px(0),
                top: px(0),
                bottom: px(0),
                padding: UiRect::all(screen_padding()),
                flex_direction: FlexDirection::Column,
                row_gap: responsive_compact_gap(),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(THEME_OVERLAY_SOFT),
        ))
        .id();
    commands.entity(parent).add_child(overlay);
    overlay
}

/// Buttons returned by a reusable confirmation dialog. The owning screen
/// supplies the selection indices and interprets Confirm/Cancel input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ConfirmationDialogButtons {
    pub(crate) confirm: Entity,
    pub(crate) cancel: Entity,
}

/// Configuration for the reusable confirmation dialog primitive.
pub(crate) struct ConfirmationDialogSpec<'a> {
    pub(crate) title: &'a str,
    pub(crate) message: &'a str,
    pub(crate) confirm_index: usize,
    pub(crate) cancel_index: usize,
    pub(crate) confirm_label: &'a str,
    pub(crate) cancel_label: &'a str,
}

/// Creates a modal confirmation surface with a danger-styled confirm action
/// and a neutral cancel action. The caller owns the decision and its effects.
pub(crate) fn spawn_confirmation_dialog(
    commands: &mut Commands,
    parent: Entity,
    spec: ConfirmationDialogSpec<'_>,
) -> ConfirmationDialogButtons {
    let overlay = spawn_overlay(commands, parent);
    commands.entity(overlay).insert(UiConfirmationDialog);

    let panel = commands
        .spawn((
            UiSurface,
            Node {
                width: percent(100),
                min_width: px(0),
                max_width: px(UI_ACTION_MAX_WIDTH_PX),
                padding: UiRect::all(responsive_surface_padding()),
                flex_direction: FlexDirection::Column,
                row_gap: responsive_compact_gap(),
                border: UiRect::all(px(1)),
                ..default()
            },
            BorderColor::all(THEME_BLOOD),
            BackgroundColor(THEME_PANEL),
        ))
        .id();
    commands.entity(overlay).add_child(panel);
    spawn_label(commands, panel, spec.title);
    spawn_muted_label(commands, panel, spec.message);

    let actions = commands
        .spawn(Node {
            width: percent(100),
            flex_direction: FlexDirection::Row,
            column_gap: responsive_compact_gap(),
            justify_content: JustifyContent::End,
            align_items: AlignItems::Center,
            ..default()
        })
        .id();
    commands.entity(panel).add_child(actions);

    let (confirm, _) = spawn_danger_action_button_with_text(
        commands,
        actions,
        spec.confirm_index,
        spec.confirm_label,
    );
    let (cancel, _) = spawn_compact_action_button_with_text(
        commands,
        actions,
        spec.cancel_index,
        spec.cancel_label,
    );

    ConfirmationDialogButtons { confirm, cancel }
}

fn action_button_group_node() -> Node {
    Node {
        // This outer frame establishes the available width for the intrinsic stack.
        width: percent(100),
        min_width: px(0),
        max_width: px(UI_ACTION_MAX_WIDTH_PX),
        flex_direction: FlexDirection::Column,
        flex_shrink: 0.0,
        align_self: AlignSelf::FlexStart,
        align_items: AlignItems::FlexStart,
        margin: UiRect {
            top: Val::Auto,
            ..default()
        },
        ..default()
    }
}

fn action_button_stack_node() -> Node {
    Node {
        // The stack takes the width of its widest intrinsic button, bounded by
        // the definite outer frame. Stretch alignment then gives every button
        // that same width without measuring and feeding widths back into layout.
        width: Val::Auto,
        min_width: px(0),
        max_width: percent(100),
        flex_direction: FlexDirection::Column,
        row_gap: responsive_compact_gap(),
        flex_shrink: 1.0,
        align_self: AlignSelf::FlexStart,
        align_items: AlignItems::Stretch,
        ..default()
    }
}

fn spawn_action_button_group_nodes(
    commands: &mut Commands,
    parent: Entity,
    stack_node: Node,
) -> (Entity, Entity) {
    let frame = commands
        .spawn((UiActionButtonGroup, action_button_group_node()))
        .id();
    let stack = commands.spawn((UiActionButtonStack, stack_node)).id();
    commands.entity(frame).add_child(stack);
    commands.entity(parent).add_child(frame);
    (frame, stack)
}

/// Creates a stable intrinsic-width action-button stack inside a width-bounded frame.
/// The returned stack is the stable host for keyed children; the automatic
/// organizer recognizes both layers and will not move those children elsewhere.
pub(crate) fn spawn_action_button_group(commands: &mut Commands, parent: Entity) -> Entity {
    spawn_action_button_group_nodes(commands, parent, action_button_stack_node()).1
}

/// Creates an action-button stack that fills its width-bounded outer frame.
/// This is intended for screens, such as the pause menu, whose actions should
/// retain a panel-wide visual treatment rather than sizing to their labels.
pub(crate) fn spawn_full_width_action_button_group(
    commands: &mut Commands,
    parent: Entity,
) -> Entity {
    let stack_node = Node {
        width: percent(100),
        ..action_button_stack_node()
    };
    spawn_action_button_group_nodes(commands, parent, stack_node).1
}

fn action_button_node() -> Node {
    Node {
        width: Val::Auto,
        min_width: px(UI_ACTION_BUTTON_MIN_WIDTH_PX),
        min_height: touch_target_size(),
        flex_grow: 0.0,
        flex_shrink: 0.0,
        padding: UiRect::axes(
            responsive_vmin(UI_ACTION_PADDING_HORIZONTAL_VMIN),
            responsive_vmin(UI_ACTION_PADDING_VERTICAL_VMIN),
        ),
        border: UiRect::all(px(1)),
        border_radius: BorderRadius::all(px(3)),
        flex_direction: FlexDirection::Row,
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        // The intrinsic stack stretches every button to the same widest-content width.
        align_self: AlignSelf::Stretch,
        ..default()
    }
}

/// The two content slots created by a shared Options/settings row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptionRowSlots {
    pub row: Entity,
    pub label: Entity,
    pub controls: Entity,
}

#[derive(Component)]
struct OptionRowLabelSlot;

#[derive(Component)]
struct OptionRowControlsSlot;

fn option_row_node() -> Node {
    Node {
        width: percent(100),
        min_width: px(0),
        min_height: touch_target_size(),
        padding: UiRect::axes(responsive_surface_padding(), responsive_vmin(0.833)),
        border: UiRect::all(px(1)),
        flex_direction: FlexDirection::Row,
        flex_wrap: FlexWrap::NoWrap,
        column_gap: responsive_compact_gap(),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::SpaceBetween,
        ..default()
    }
}

fn option_row_label_node() -> Node {
    Node {
        min_width: px(0),
        flex_grow: 1.0,
        flex_shrink: 1.0,
        flex_direction: FlexDirection::Column,
        row_gap: px(2),
        align_items: AlignItems::Start,
        ..default()
    }
}

fn option_row_controls_node() -> Node {
    Node {
        min_width: px(0),
        flex_shrink: 0.0,
        flex_direction: FlexDirection::Row,
        column_gap: responsive_compact_gap(),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::End,
        ..default()
    }
}

fn compact_action_button_node() -> Node {
    Node {
        width: Val::Auto,
        min_width: px(76),
        max_width: px(180),
        min_height: touch_target_size(),
        flex_grow: 0.0,
        flex_shrink: 0.0,
        padding: UiRect::axes(
            responsive_vmin(1.111),
            responsive_vmin(UI_ACTION_PADDING_VERTICAL_VMIN),
        ),
        border: UiRect::all(px(1)),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..default()
    }
}

fn option_value_node() -> Node {
    Node {
        min_width: px(58),
        min_height: touch_target_size(),
        flex_shrink: 0.0,
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        ..default()
    }
}

/// Creates the shared landscape option row: the option name stays on the left
/// and its controls stay together on the right.
pub fn spawn_option_row(commands: &mut Commands, parent: Entity) -> OptionRowSlots {
    let row = commands
        .spawn((
            UiSurface,
            option_row_node(),
            BorderColor::all(THEME_BORDER),
            BackgroundColor(THEME_SURFACE),
        ))
        .id();
    let label = commands
        .spawn((OptionRowLabelSlot, option_row_label_node()))
        .id();
    let controls = commands
        .spawn((OptionRowControlsSlot, option_row_controls_node()))
        .id();

    commands.entity(row).add_child(label);
    commands.entity(row).add_child(controls);
    commands.entity(parent).add_child(row);

    OptionRowSlots {
        row,
        label,
        controls,
    }
}

/// Adds a current setting value to the right-hand control group.
pub fn spawn_option_value(
    commands: &mut Commands,
    parent: Entity,
    text: impl Into<String>,
) -> Entity {
    let value = commands
        .spawn((
            Text::new(text.into()),
            option_value_node(),
            TextLayout::new(Justify::Center, LineBreak::WordOrCharacter),
            TextContent,
            TextFont::from_font_size(muted_font_size()),
            TextColor(THEME_TEXT),
        ))
        .id();
    commands.entity(parent).add_child(value);
    value
}

/// Spawns a standard horizontal button for option rows and persistent footers.
pub fn spawn_compact_action_button(
    commands: &mut Commands,
    parent: Entity,
    index: usize,
    label: impl Into<String>,
) -> Entity {
    spawn_compact_action_button_with_text(commands, parent, index, label).0
}

/// Creates a compact action button and returns its text entity for retained-row updates.
pub(crate) fn spawn_compact_action_button_with_text(
    commands: &mut Commands,
    parent: Entity,
    index: usize,
    label: impl Into<String>,
) -> (Entity, Entity) {
    let label = commands
        .spawn((
            Text::new(label.into()),
            Node {
                width: Val::Auto,
                flex_grow: 0.0,
                flex_shrink: 1.0,
                ..default()
            },
            TextLayout::new(Justify::Center, LineBreak::WordBoundary),
            TextContent,
            TextFont::from_font_size(muted_font_size()),
            TextColor(THEME_TEXT),
        ))
        .id();
    let button = commands
        .spawn((
            Button,
            Hovered::default(),
            UiTouchTargetShape::MinimumBounds {
                width: UI_TOUCH_TARGET_PX as u16,
                height: UI_TOUCH_TARGET_PX as u16,
            },
            ChoiceButton { index },
            UiActionButton,
            UiStyledButton,
            compact_action_button_node(),
            BorderColor::all(THEME_BORDER),
            BackgroundColor(THEME_SURFACE),
        ))
        .id();
    commands.entity(button).add_child(label);
    commands.entity(parent).add_child(button);
    (button, label)
}

/// Creates a danger action and returns its label entity for retained-row updates.
pub(crate) fn spawn_danger_action_button_with_text(
    commands: &mut Commands,
    parent: Entity,
    index: usize,
    label: impl Into<String>,
) -> (Entity, Entity) {
    let (button, label) = spawn_compact_action_button_with_text(commands, parent, index, label);
    commands.entity(button).insert((
        UiDangerButton,
        BorderColor::all(THEME_BLOOD),
        BackgroundColor(THEME_BLOOD_DARK),
    ));
    (button, label)
}

#[derive(Component)]
struct UiIconName(String);

#[derive(Resource, Default)]
struct UiIconAssets(HashMap<String, Handle<Image>>);

#[derive(Resource, Default)]
struct UiGothicAssets {
    button_states: Option<Handle<Image>>,
    health_gauge_frame: Option<Handle<Image>>,
    scrollbar_track: Option<Handle<Image>>,
    scrollbar_thumb: Option<Handle<Image>>,
    corner_arch_left: Option<Handle<Image>>,
    corner_arch_right: Option<Handle<Image>>,
    divider_ornate: Option<Handle<Image>>,
    divider_plain: Option<Handle<Image>>,
    divider_crest: Option<Handle<Image>>,
    divider_arrow: Option<Handle<Image>>,
    vertical_dividers: Option<Handle<Image>>,
    compact_panels: Option<Handle<Image>>,
    font: Option<Handle<Font>>,
}

#[derive(Component)]
struct UiGothicFontApplied;

#[derive(Component)]
struct UiTextHeading;

#[derive(Component, Clone, Copy)]
struct UiGothicCorner {
    right: bool,
    flip_y: bool,
}

#[derive(Component)]
struct UiHealthGaugeFrame;

/// Reusable decorative separator styles from the Gothic UI asset set.
#[derive(Clone, Copy)]
pub enum GothicDividerStyle {
    Ornate,
    Plain,
    Crest,
    Arrow,
    VerticalLeft,
    VerticalRight,
}

#[derive(Component, Clone, Copy)]
struct UiGothicDivider(GothicDividerStyle);

/// Compact-frame treatments retained for bounded Gothic content cards.
#[derive(Clone, Copy)]
pub enum GothicCompactPanelStyle {
    Ornate,
    Accented,
}

#[derive(Component, Clone, Copy)]
struct UiGothicCompactPanel(GothicCompactPanelStyle);

fn icon_asset_reference(icon: &str) -> String {
    if icon.starts_with("mod:") || icon.contains('/') {
        icon.to_string()
    } else {
        format!("icons/ui/{icon}.png")
    }
}

/// Resolve semantic icon names into actual PNG sprites from the selected game
/// data folder. Missing images are logged and omitted, never replaced by text.
fn resolve_ui_icons(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut cache: ResMut<UiIconAssets>,
    mut logged_missing: Local<HashSet<String>>,
    icons: Query<(Entity, &UiIconName)>,
) {
    for (entity, icon) in &icons {
        let reference = icon_asset_reference(&icon.0);
        if let Some(image) = cache.0.get(&reference) {
            commands
                .entity(entity)
                .insert(ImageNode::new(image.clone()))
                .remove::<UiIconName>();
            continue;
        }

        match crate::asset_loading::load_image_from_data(&mut images, &reference) {
            Ok(image) => {
                cache.0.insert(reference.clone(), image.clone());
                commands
                    .entity(entity)
                    .insert(ImageNode::new(image))
                    .remove::<UiIconName>();
            }
            Err(error) => {
                if logged_missing.insert(reference.clone()) {
                    warn!("Could not load UI icon {reference}: {error}");
                }
                commands.entity(entity).remove::<UiIconName>();
            }
        }
    }
}

#[derive(SystemParam)]
struct UiGothicAssetTargets<'w, 's> {
    buttons: Query<'w, 's, Entity, (With<UiStyledButton>, Without<ImageNode>)>,
    gauge_frames: Query<'w, 's, Entity, (With<UiHealthGaugeFrame>, Without<ImageNode>)>,
    corners: Query<'w, 's, (Entity, &'static UiGothicCorner), Without<ImageNode>>,
    scrollbar_tracks: Query<'w, 's, Entity, (With<UiGothicScrollbarTrack>, Without<ImageNode>)>,
    scrollbar_thumbs: Query<'w, 's, Entity, (With<UiGothicScrollbarThumb>, Without<ImageNode>)>,
}

fn resolve_ui_gothic_assets(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut cache: ResMut<UiGothicAssets>,
    mut logged_missing: Local<HashSet<String>>,
    targets: UiGothicAssetTargets,
) {
    if cache.button_states.is_none() {
        match crate::asset_loading::load_image_from_data(&mut images, "ui/button_states.png") {
            Ok(image) => cache.button_states = Some(image),
            Err(error) if logged_missing.insert("ui/button_states.png".to_string()) => {
                warn!("Could not load Gothic button skin: {error}");
            }
            Err(_) => {}
        }
    }
    if cache.corner_arch_left.is_none() {
        match crate::asset_loading::load_image_from_data(&mut images, "ui/corner_arch_left.png") {
            Ok(image) => cache.corner_arch_left = Some(image),
            Err(error) if logged_missing.insert("ui/corner_arch_left.png".to_string()) => {
                warn!("Could not load Gothic left-corner ornament: {error}");
            }
            Err(_) => {}
        }
    }
    if cache.corner_arch_right.is_none() {
        match crate::asset_loading::load_image_from_data(&mut images, "ui/corner_arch_right.png") {
            Ok(image) => cache.corner_arch_right = Some(image),
            Err(error) if logged_missing.insert("ui/corner_arch_right.png".to_string()) => {
                warn!("Could not load Gothic right-corner ornament: {error}");
            }
            Err(_) => {}
        }
    }
    if cache.compact_panels.is_none() {
        match crate::asset_loading::load_image_from_data(&mut images, "ui/small_panels.png") {
            Ok(image) => cache.compact_panels = Some(image),
            Err(error) if logged_missing.insert("ui/small_panels.png".to_string()) => {
                warn!("Could not load Gothic compact panels: {error}");
            }
            Err(_) => {}
        }
    }
    if cache.divider_ornate.is_none() {
        match crate::asset_loading::load_image_from_data(
            &mut images,
            "ui/divider_horizontal_ornate.png",
        ) {
            Ok(image) => cache.divider_ornate = Some(image),
            Err(error) if logged_missing.insert("ui/divider_horizontal_ornate.png".to_string()) => {
                warn!("Could not load Gothic ornate divider: {error}");
            }
            Err(_) => {}
        }
    }
    if cache.divider_plain.is_none() {
        match crate::asset_loading::load_image_from_data(
            &mut images,
            "ui/divider_horizontal_plain.png",
        ) {
            Ok(image) => cache.divider_plain = Some(image),
            Err(error) if logged_missing.insert("ui/divider_horizontal_plain.png".to_string()) => {
                warn!("Could not load Gothic plain divider: {error}");
            }
            Err(_) => {}
        }
    }
    if cache.divider_arrow.is_none() {
        match crate::asset_loading::load_image_from_data(&mut images, "ui/divider_arrow.png") {
            Ok(image) => cache.divider_arrow = Some(image),
            Err(error) if logged_missing.insert("ui/divider_arrow.png".to_string()) => {
                warn!("Could not load Gothic arrow divider: {error}");
            }
            Err(_) => {}
        }
    }
    if cache.vertical_dividers.is_none() {
        match crate::asset_loading::load_image_from_data(&mut images, "ui/vertical_dividers.png") {
            Ok(image) => cache.vertical_dividers = Some(image),
            Err(error) if logged_missing.insert("ui/vertical_dividers.png".to_string()) => {
                warn!("Could not load Gothic vertical dividers: {error}");
            }
            Err(_) => {}
        }
    }
    if cache.divider_crest.is_none() {
        match crate::asset_loading::load_image_from_data(&mut images, "ui/divider_gothic_crest.png")
        {
            Ok(image) => cache.divider_crest = Some(image),
            Err(error) if logged_missing.insert("ui/divider_gothic_crest.png".to_string()) => {
                warn!("Could not load Gothic crest divider: {error}");
            }
            Err(_) => {}
        }
    }
    if cache.scrollbar_track.is_none() {
        match crate::asset_loading::load_image_from_data(&mut images, "ui/scrollbar_track.png") {
            Ok(image) => cache.scrollbar_track = Some(image),
            Err(error) if logged_missing.insert("ui/scrollbar_track.png".to_string()) => {
                warn!("Could not load Gothic scrollbar track: {error}");
            }
            Err(_) => {}
        }
    }
    if cache.scrollbar_thumb.is_none() {
        match crate::asset_loading::load_image_from_data(&mut images, "ui/scrollbar_thumb.png") {
            Ok(image) => cache.scrollbar_thumb = Some(image),
            Err(error) if logged_missing.insert("ui/scrollbar_thumb.png".to_string()) => {
                warn!("Could not load Gothic scrollbar thumb: {error}");
            }
            Err(_) => {}
        }
    }
    if cache.health_gauge_frame.is_none() {
        match crate::asset_loading::load_image_from_data(&mut images, "ui/health_gauge_gothic.png")
        {
            Ok(image) => cache.health_gauge_frame = Some(image),
            Err(error) if logged_missing.insert("ui/health_gauge_gothic.png".to_string()) => {
                warn!("Could not load Gothic health-gauge frame: {error}");
            }
            Err(_) => {}
        }
    }

    if let Some(image) = cache.button_states.as_ref() {
        let slicer = TextureSlicer {
            border: BorderRect::axes(24.0, 22.0),
            max_corner_scale: 0.65,
            ..default()
        };
        for entity in &targets.buttons {
            commands.entity(entity).insert(ImageNode {
                image: image.clone(),
                rect: Some(Rect::new(0.0, 0.0, 225.5, 115.0)),
                image_mode: NodeImageMode::Sliced(slicer.clone()),
                visual_box: VisualBox::BorderBox,
                ..default()
            });
        }
    }

    for (entity, corner) in &targets.corners {
        let image = if corner.right {
            cache.corner_arch_right.as_ref()
        } else {
            cache.corner_arch_left.as_ref()
        };
        let Some(image) = image else { continue };
        let mut node = ImageNode::new(image.clone());
        node.flip_y = corner.flip_y;
        node.image_mode = NodeImageMode::Stretch;
        commands.entity(entity).insert(node);
    }

    if let Some(image) = cache.scrollbar_track.as_ref() {
        for entity in &targets.scrollbar_tracks {
            commands.entity(entity).insert(ImageNode {
                image: image.clone(),
                image_mode: NodeImageMode::Stretch,
                ..default()
            });
        }
    }
    if let Some(image) = cache.scrollbar_thumb.as_ref() {
        for entity in &targets.scrollbar_thumbs {
            commands.entity(entity).insert(ImageNode {
                image: image.clone(),
                image_mode: NodeImageMode::Stretch,
                ..default()
            });
        }
    }

    if let Some(image) = cache.health_gauge_frame.as_ref() {
        let slicer = TextureSlicer {
            border: BorderRect::axes(52.0, 6.0),
            max_corner_scale: 0.75,
            ..default()
        };
        for entity in &targets.gauge_frames {
            commands.entity(entity).insert(ImageNode {
                image: image.clone(),
                image_mode: NodeImageMode::Sliced(slicer.clone()),
                visual_box: VisualBox::BorderBox,
                ..default()
            });
        }
    }
}

fn resolve_ui_gothic_font(
    mut fonts: ResMut<Assets<Font>>,
    mut cache: ResMut<UiGothicAssets>,
    mut logged_missing: Local<HashSet<String>>,
) {
    if cache.font.is_some() {
        return;
    }

    match crate::asset_loading::load_font_from_data(&mut fonts, "ui/fonts/Alegreya[wght].ttf") {
        Ok(font) => cache.font = Some(font),
        Err(error) if logged_missing.insert("ui/fonts/Alegreya[wght].ttf".to_string()) => {
            warn!("Could not load bundled Alegreya UI font: {error}");
        }
        Err(_) => {}
    }
}

type UiGothicFontQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        Option<&'static mut TextFont>,
        Option<&'static UiTextHeading>,
    ),
    (With<Text>, Without<UiGothicFontApplied>),
>;

fn apply_gothic_ui_font(
    mut commands: Commands,
    cache: Res<UiGothicAssets>,
    mut text_fonts: UiGothicFontQuery<'_, '_>,
) {
    let Some(font) = cache.font.as_ref() else {
        return;
    };

    for (entity, maybe_text_font, heading) in &mut text_fonts {
        let weight = if heading.is_some() {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        };
        if let Some(mut text_font) = maybe_text_font {
            text_font.font = font.clone().into();
            text_font.weight = weight;
            commands.entity(entity).insert(UiGothicFontApplied);
        } else {
            let text_font = TextFont {
                font: font.clone().into(),
                weight,
                ..default()
            };
            commands
                .entity(entity)
                .insert((text_font, UiGothicFontApplied));
        }
    }
}

fn resolve_ui_gothic_dividers(
    mut commands: Commands,
    cache: Res<UiGothicAssets>,
    dividers: Query<(Entity, &UiGothicDivider), Without<ImageNode>>,
) {
    for (entity, divider) in &dividers {
        let (image, rect) = match divider.0 {
            GothicDividerStyle::Ornate => (cache.divider_ornate.as_ref(), None),
            GothicDividerStyle::Plain => (cache.divider_plain.as_ref(), None),
            GothicDividerStyle::Crest => (cache.divider_crest.as_ref(), None),
            GothicDividerStyle::Arrow => (cache.divider_arrow.as_ref(), None),
            GothicDividerStyle::VerticalLeft => (
                cache.vertical_dividers.as_ref(),
                Some(Rect::new(0.0, 0.0, 85.0, 345.0)),
            ),
            GothicDividerStyle::VerticalRight => (
                cache.vertical_dividers.as_ref(),
                Some(Rect::new(85.0, 0.0, 170.0, 345.0)),
            ),
        };
        let Some(image) = image else { continue };
        let mut node = ImageNode::new(image.clone());
        node.rect = rect;
        node.image_mode = NodeImageMode::Stretch;
        commands.entity(entity).insert(node);
    }
}

fn resolve_ui_gothic_compact_panels(
    mut commands: Commands,
    cache: Res<UiGothicAssets>,
    compact_panels: Query<(Entity, &UiGothicCompactPanel), Without<ImageNode>>,
) {
    let Some(image) = cache.compact_panels.as_ref() else {
        return;
    };

    for (entity, panel) in &compact_panels {
        let index = match panel.0 {
            GothicCompactPanelStyle::Ornate => 155.0,
            GothicCompactPanelStyle::Accented => 310.0,
        };
        let node = ImageNode {
            image: image.clone(),
            rect: Some(Rect::new(index, 0.0, index + 155.0, 185.0)),
            image_mode: NodeImageMode::Sliced(TextureSlicer {
                border: BorderRect::axes(24.0, 24.0),
                max_corner_scale: 0.65,
                ..default()
            }),
            visual_box: VisualBox::BorderBox,
            ..default()
        };
        commands.entity(entity).insert(node);
    }
}

pub fn spawn_action_button(
    commands: &mut Commands,
    parent: Entity,
    index: usize,
    icon: impl Into<String>,
    label: impl Into<String>,
) -> Entity {
    spawn_action_button_with_text(commands, parent, index, icon, label).0
}

/// Creates a centred icon-and-label action button with an explicit minimum width.
/// Wider menu layouts can use this without changing the intrinsic sizing of other groups.
pub(crate) fn spawn_action_button_with_min_width(
    commands: &mut Commands,
    parent: Entity,
    index: usize,
    icon: impl Into<String>,
    label: impl Into<String>,
    min_width: f32,
) -> Entity {
    let button = spawn_action_button(commands, parent, index, icon, label);
    commands.entity(button).insert(Node {
        min_width: px(min_width.max(UI_ACTION_BUTTON_MIN_WIDTH_PX)),
        ..action_button_node()
    });
    button
}

/// Creates an action button and returns its text entity for retained-row updates.
pub(crate) fn spawn_action_button_with_text(
    commands: &mut Commands,
    parent: Entity,
    index: usize,
    icon: impl Into<String>,
    label: impl Into<String>,
) -> (Entity, Entity) {
    let icon = icon.into();
    let label = label.into();
    let icon_entity = commands
        .spawn((
            Node {
                width: px(22),
                height: px(22),
                min_width: px(22),
                min_height: px(22),
                flex_shrink: 0.0,
                ..default()
            },
            UiIconName(icon),
        ))
        .id();
    let label_entity = commands
        .spawn((
            Text::new(label),
            Node {
                width: Val::Auto,
                flex_grow: 0.0,
                flex_shrink: 1.0,
                ..default()
            },
            TextLayout::new(Justify::Left, LineBreak::WordBoundary),
            TextContent,
            TextFont::from_font_size(label_font_size()),
            TextColor(THEME_TEXT),
        ))
        .id();
    let content = commands
        .spawn(Node {
            width: Val::Auto,
            flex_direction: FlexDirection::Row,
            column_gap: responsive_compact_gap(),
            align_items: AlignItems::Center,
            ..default()
        })
        .id();
    commands
        .entity(content)
        .add_children(&[icon_entity, label_entity]);
    let button = commands
        .spawn((
            Button,
            Hovered::default(),
            UiTouchTargetShape::MinimumHeight,
            ChoiceButton { index },
            UiActionButton,
            UiStackedActionButton,
            UiStyledButton,
            action_button_node(),
            BorderColor::all(THEME_BORDER),
            BackgroundColor(THEME_SURFACE),
        ))
        .id();
    commands.entity(button).add_child(content);
    commands.entity(parent).add_child(button);
    (button, label_entity)
}

/// Creates a compact, icon-only action button that participates in the shared
/// ChoiceButton -> semantic-input pipeline without entering vertical menu grouping.
pub(crate) fn spawn_icon_action_button(
    commands: &mut Commands,
    parent: Entity,
    index: usize,
    icon: impl Into<String>,
) -> Entity {
    let button = commands
        .spawn((
            Button,
            Hovered::default(),
            UiTouchTargetShape::MinimumHeight,
            ChoiceButton { index },
            UiActionButton,
            UiStyledButton,
            Node {
                width: touch_target_size(),
                height: touch_target_size(),
                min_width: touch_target_size(),
                min_height: touch_target_size(),
                flex_shrink: 0.0,
                padding: UiRect::all(px(3)),
                border: UiRect::all(px(1)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BorderColor::all(THEME_BORDER),
            BackgroundColor(THEME_SURFACE),
            children![(
                Node {
                    width: px(22),
                    height: px(22),
                    min_width: px(22),
                    min_height: px(22),
                    flex_shrink: 0.0,
                    ..default()
                },
                UiIconName(icon.into()),
            )],
        ))
        .id();
    commands.entity(parent).add_child(button);
    button
}

pub fn spawn_action_button_with_detail(
    commands: &mut Commands,
    parent: Entity,
    index: usize,
    icon: impl Into<String>,
    label: impl Into<String>,
    detail: impl Into<String>,
) -> Entity {
    spawn_action_button_with_detail_layout(commands, parent, index, icon, label, detail, true)
}

/// Creates a detail button whose position is owned by its containing canvas.
/// It is not enrolled in the shared vertical action-button group.
pub(crate) fn spawn_positioned_action_button_with_detail(
    commands: &mut Commands,
    parent: Entity,
    index: usize,
    icon: impl Into<String>,
    label: impl Into<String>,
    detail: impl Into<String>,
) -> Entity {
    spawn_action_button_with_detail_layout(commands, parent, index, icon, label, detail, false)
}

fn spawn_action_button_with_detail_layout(
    commands: &mut Commands,
    parent: Entity,
    index: usize,
    icon: impl Into<String>,
    label: impl Into<String>,
    detail: impl Into<String>,
    stacked: bool,
) -> Entity {
    let label = label.into();
    let detail = detail.into();
    let mut button = commands.spawn((
        Button,
        Hovered::default(),
        UiTouchTargetShape::MinimumHeight,
        ChoiceButton { index },
        UiActionButton,
        UiStyledButton,
        action_button_node(),
        BorderColor::all(THEME_BORDER),
        BackgroundColor(THEME_SURFACE),
        children![(
            Node {
                width: Val::Auto,
                flex_direction: FlexDirection::Row,
                column_gap: responsive_compact_gap(),
                align_items: AlignItems::Center,
                ..default()
            },
            children![
                (
                    Node {
                        width: px(22),
                        height: px(22),
                        min_width: px(22),
                        min_height: px(22),
                        flex_shrink: 0.0,
                        ..default()
                    },
                    UiIconName(icon.into()),
                ),
                (
                    Node {
                        width: Val::Auto,
                        flex_grow: 0.0,
                        flex_shrink: 1.0,
                        flex_direction: FlexDirection::Column,
                        row_gap: px(2),
                        ..default()
                    },
                    children![
                        (
                            Text::new(label),
                            Node {
                                width: Val::Auto,
                                ..default()
                            },
                            TextLayout::new(Justify::Left, LineBreak::WordBoundary),
                            TextContent,
                            TextFont::from_font_size(label_font_size()),
                            TextColor(THEME_TEXT),
                        ),
                        (
                            Text::new(detail),
                            Node {
                                width: Val::Auto,
                                ..default()
                            },
                            TextLayout::new(Justify::Left, LineBreak::WordBoundary),
                            TextContent,
                            TextFont::from_font_size(muted_font_size()),
                            TextColor(THEME_MUTED),
                        ),
                    ],
                ),
            ],
        )],
    ));
    if stacked {
        button.insert(UiStackedActionButton);
    }
    let button = button.id();
    commands.entity(parent).add_child(button);
    button
}
pub fn spawn_menu_button(
    commands: &mut Commands,
    parent: Entity,
    icon: impl Into<String>,
) -> Entity {
    let button = commands
        .spawn((
            Button,
            Hovered::default(),
            UiTouchTargetShape::Square,
            UiMenuButton,
            UiStyledButton,
            Node {
                width: touch_target_size(),
                min_width: touch_target_size(),
                height: touch_target_size(),
                min_height: touch_target_size(),
                border: UiRect::all(px(1)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BorderColor::all(THEME_BORDER),
            BackgroundColor(THEME_SURFACE),
            children![(
                Node {
                    width: px(26),
                    height: px(26),
                    ..default()
                },
                UiIconName(icon.into())
            )],
        ))
        .id();
    #[cfg(target_os = "android")]
    commands.entity(button).insert(UiManualActivation);
    commands.entity(parent).add_child(button);
    button
}

pub fn spawn_health_gauge(
    commands: &mut Commands,
    parent: Entity,
    current: i32,
    maximum: i32,
) -> Entity {
    // Preserve the original auto-sized layout for the transitional encounter UI.
    spawn_health_gauge_inner(commands, parent, current, maximum, None)
}

/// Spawn a shared health gauge with an explicit visual height.
///
/// Use this when a screen has a different information hierarchy from the
/// transitional encounter screen. The legacy helper retains its original layout.
pub fn spawn_health_gauge_with_height(
    commands: &mut Commands,
    parent: Entity,
    current: i32,
    maximum: i32,
    height: f32,
) -> Entity {
    let height = if height.is_finite() {
        height.max(1.0)
    } else {
        28.0
    };
    spawn_health_gauge_inner(commands, parent, current, maximum, Some(height))
}

// The fill extends beneath the side rails of the 948 × 40 Gothic frame asset.
const UI_HEALTH_GAUGE_FILL_LEFT_PERCENT: f32 = 1.0;
const UI_HEALTH_GAUGE_FILL_WIDTH_PERCENT: f32 = 98.0;
const UI_HEALTH_GAUGE_FILL_TOP_PERCENT: f32 = 17.5;
const UI_HEALTH_GAUGE_FILL_HEIGHT_PERCENT: f32 = 45.0;

fn spawn_health_gauge_inner(
    commands: &mut Commands,
    parent: Entity,
    current: i32,
    maximum: i32,
    height: Option<f32>,
) -> Entity {
    let gauge_ratio = gauge_ratio(current, maximum);
    let node = if let Some(height) = height {
        Node {
            width: percent(100),
            min_width: px(0),
            height: px(height),
            min_height: px(height),
            max_height: px(height),
            position_type: PositionType::Relative,
            ..default()
        }
    } else {
        Node {
            width: percent(100),
            min_width: px(0),
            min_height: px(28),
            position_type: PositionType::Relative,
            ..default()
        }
    };
    let gauge = commands
        .spawn((
            UiHealthGauge { current, maximum },
            node,
            // The gauge container stays transparent; the Gothic frame asset owns
            // the visible border and leaves the empty health channel see-through.
            children![
                (
                    UiHealthGaugeFill,
                    Node {
                        width: percent(gauge_ratio * UI_HEALTH_GAUGE_FILL_WIDTH_PERCENT),
                        height: percent(UI_HEALTH_GAUGE_FILL_HEIGHT_PERCENT),
                        position_type: PositionType::Absolute,
                        left: percent(UI_HEALTH_GAUGE_FILL_LEFT_PERCENT),
                        top: percent(UI_HEALTH_GAUGE_FILL_TOP_PERCENT),
                        ..default()
                    },
                    BackgroundColor(THEME_BLOOD),
                ),
                (
                    UiHealthGaugeFrame,
                    Node {
                        width: percent(100),
                        height: percent(100),
                        position_type: PositionType::Absolute,
                        left: px(0),
                        top: px(0),
                        ..default()
                    },
                ),
            ],
        ))
        .id();
    commands.entity(parent).add_child(gauge);
    gauge
}

pub fn spawn_context_message(
    commands: &mut Commands,
    parent: Entity,
    message: impl Into<String>,
) -> Entity {
    let message = commands
        .spawn((
            UiContextMessage,
            Node {
                width: percent(100),
                min_width: px(0),
                max_width: percent(100),
                padding: UiRect::axes(responsive_surface_padding(), responsive_vmin(1.111)),
                border: UiRect::all(px(1)),
                flex_shrink: 1.0,
                ..default()
            },
            BorderColor::all(THEME_ACCENT),
            BackgroundColor(THEME_SURFACE_STRONG),
            children![(
                Text::new(message.into()),
                Node {
                    width: percent(100),
                    min_width: px(0),
                    max_width: percent(100),
                    ..default()
                },
                TextLayout::new(Justify::Left, LineBreak::WordOrCharacter),
                TextContent,
                TextFont::from_font_size(label_font_size()),
                TextColor(THEME_TEXT),
            )],
        ))
        .id();
    commands.entity(parent).add_child(message);
    message
}

fn sync_ui_health_gauges(
    gauges: Query<(&UiHealthGauge, &Children), Changed<UiHealthGauge>>,
    mut fills: Query<&mut Node, With<UiHealthGaugeFill>>,
) {
    for (gauge, children) in &gauges {
        let ratio = gauge_ratio(gauge.current, gauge.maximum);
        for child in children.iter() {
            if let Ok(mut fill) = fills.get_mut(child) {
                fill.width = percent(ratio * UI_HEALTH_GAUGE_FILL_WIDTH_PERCENT);
            }
        }
    }
}

fn button_visual_colors(
    pressed: bool,
    hovered: bool,
    selected: bool,
    warm: bool,
    danger: bool,
) -> (Color, Color) {
    if danger {
        if pressed {
            (
                Color::srgb(0.82, 0.12, 0.09),
                Color::srgb(0.22, 0.025, 0.02),
            )
        } else if hovered || selected {
            (THEME_BLOOD, Color::srgb(0.17, 0.025, 0.02))
        } else {
            (Color::srgba(0.48, 0.10, 0.08, 0.95), THEME_BLOOD_DARK)
        }
    } else if warm {
        if pressed {
            (THEME_ACCENT, THEME_PRESSED)
        } else if hovered || selected {
            (THEME_ACCENT, THEME_HOVER)
        } else {
            (THEME_ACCENT, THEME_SELECTED)
        }
    } else if pressed {
        (THEME_ACCENT, THEME_PRESSED)
    } else if hovered {
        (THEME_ACCENT, THEME_HOVER)
    } else if selected {
        (THEME_ACCENT, THEME_SELECTED)
    } else {
        (THEME_BORDER, THEME_SURFACE)
    }
}

#[allow(clippy::type_complexity)] // ECS query combines widget state and visual components.
fn interpolate_ui_color(from: Color, to: Color, amount: f32) -> Color {
    let from = from.to_srgba();
    let to = to.to_srgba();
    let amount = amount.clamp(0.0, 1.0);
    Color::srgba(
        from.red + (to.red - from.red) * amount,
        from.green + (to.green - from.green) * amount,
        from.blue + (to.blue - from.blue) * amount,
        from.alpha + (to.alpha - from.alpha) * amount,
    )
}

/// Updates action-button selection without rebuilding the owning screen.
fn sync_action_button_selection(
    navigation: Res<NavigationState>,
    mut commands: Commands,
    buttons: Query<(Entity, &ChoiceButton, Has<UiSelected>), With<UiActionButton>>,
) {
    if !navigation.is_changed() {
        return;
    }
    for (entity, choice, selected) in &buttons {
        let should_be_selected = choice.index == navigation.selected;
        if should_be_selected == selected {
            continue;
        }
        if should_be_selected {
            commands.entity(entity).insert(UiSelected);
        } else {
            commands.entity(entity).remove::<UiSelected>();
        }
    }
}

#[allow(clippy::type_complexity)] // for buttons
fn sync_ui_button_visuals(
    time: Res<Time>,
    mut commands: Commands,
    mut buttons: Query<
        (
            Entity,
            &Hovered,
            Has<Pressed>,
            Option<&UiSelected>,
            Has<UiWarmButton>,
            Has<UiDangerButton>,
            &mut BorderColor,
            &mut BackgroundColor,
            Option<&mut ImageNode>,
            Option<&mut UiButtonVisualState>,
        ),
        With<UiStyledButton>,
    >,
) {
    let smoothing = 1.0 - (-20.0 * time.delta_secs()).exp();
    for (
        entity,
        hovered,
        pressed,
        selected,
        warm,
        danger,
        mut border,
        mut background,
        mut image,
        mut state,
    ) in &mut buttons
    {
        let (target_border, target_background) =
            button_visual_colors(pressed, hovered.get(), selected.is_some(), warm, danger);
        let (border_color, background_color) = if let Some(state) = state.as_deref_mut() {
            state.border = interpolate_ui_color(state.border, target_border, smoothing);
            state.background = interpolate_ui_color(state.background, target_background, smoothing);
            (state.border, state.background)
        } else {
            commands.entity(entity).insert(UiButtonVisualState {
                border: target_border,
                background: target_background,
            });
            (target_border, target_background)
        };
        border.set_all(border_color);
        *background = BackgroundColor(background_color);
        if let Some(image) = image.as_deref_mut() {
            let left = if pressed || selected.is_some() {
                451.0
            } else if hovered.get() || warm {
                225.5
            } else {
                0.0
            };
            let rect = Rect::new(left, 0.0, left + 225.5, 115.0);
            if image.rect != Some(rect) {
                image.rect = Some(rect);
            }
            let tint = if danger {
                Color::srgb(1.0, 0.62, 0.58)
            } else {
                Color::WHITE
            };
            if image.color != tint {
                image.color = tint;
            }
        }
    }
}

pub(crate) fn gauge_ratio(current: i32, maximum: i32) -> f32 {
    if maximum <= 0 {
        0.0
    } else {
        (current.max(0) as f32 / maximum as f32).clamp(0.0, 1.0)
    }
}

fn process_ime_events(
    mut ime: MessageReader<Ime>,
    mut keyboard_input: MessageWriter<KeyboardInput>,
    mut input_focus: ResMut<InputFocus>,
    editable_texts: Query<(), With<EditableText>>,
    mut console_focus: ResMut<ConsoleTextInputFocus>,
) {
    for event in ime.read() {
        match event {
            Ime::Commit { window, value }
                if !cfg!(target_os = "android") && console_focus.active && !value.is_empty() =>
            {
                keyboard_input.write(KeyboardInput {
                    key_code: KeyCode::Unidentified(NativeKeyCode::Unidentified),
                    logical_key: Key::Character(value.clone().into()),
                    state: ButtonState::Pressed,
                    window: *window,
                    repeat: false,
                    text: Some(value.clone().into()),
                });
            }
            Ime::Disabled { .. } if !cfg!(target_os = "android") => {
                if console_focus.active {
                    console_focus.active = false;
                    console_focus.suppress_next_back = true;
                } else if input_focus
                    .get()
                    .is_some_and(|entity| editable_texts.contains(entity))
                {
                    input_focus.clear();
                    console_focus.suppress_next_back = true;
                }
            }
            _ => {}
        }
    }
}

#[cfg(target_os = "android")]
fn android_back_to_semantic_input(
    navigation: Res<NavigationState>,
    input_focus: Res<InputFocus>,
    editable_fields: Query<(), With<LifecycleTextField>>,
    console_focus: Res<ConsoleTextInputFocus>,
    mut lifecycle_queue: ResMut<SemanticInputQueue>,
    mut gameplay_queue: ResMut<GameplayInputQueue>,
) {
    if !ANDROID_BACK_REQUESTED.swap(false, Ordering::AcqRel) {
        return;
    }

    let lifecycle_text_focused = navigation.current_screen == Some(ScreenId::Lifecycle)
        && input_focus
            .get()
            .is_some_and(|entity| editable_fields.contains(entity));

    if lifecycle_text_focused || console_focus.active {
        return;
    }

    if navigation.current_screen == Some(ScreenId::Lifecycle) {
        lifecycle_queue.0.push(InputEvent::Cancel);
    } else {
        gameplay_queue.0.push(InputEvent::Cancel);
    }
}

fn mouse_to_semantic_input(
    mouse: Res<ButtonInput<MouseButton>>,
    navigation: Res<NavigationState>,
    mut lifecycle_queue: ResMut<SemanticInputQueue>,
    mut gameplay_queue: ResMut<GameplayInputQueue>,
) {
    if !mouse.just_pressed(MouseButton::Back) {
        return;
    }

    if navigation.current_screen == Some(ScreenId::Lifecycle) {
        lifecycle_queue.0.push(InputEvent::Cancel);
    } else {
        gameplay_queue.0.push(InputEvent::Cancel);
    }
}

fn keyboard_to_semantic_input(
    keyboard: Res<ButtonInput<KeyCode>>,
    navigation: Res<NavigationState>,
    input_focus: Res<InputFocus>,
    editable_fields: Query<(), With<LifecycleTextField>>,
    mut console_focus: ResMut<ConsoleTextInputFocus>,
    mut lifecycle_queue: ResMut<SemanticInputQueue>,
    mut gameplay_queue: ResMut<GameplayInputQueue>,
) {
    if navigation.current_screen != Some(ScreenId::Console) {
        console_focus.active = false;
    }

    let lifecycle_text_focused = navigation.current_screen == Some(ScreenId::Lifecycle)
        && input_focus
            .get()
            .is_some_and(|entity| editable_fields.contains(entity));

    let mappings = [
        (KeyCode::ArrowUp, InputEvent::Up),
        (KeyCode::ArrowDown, InputEvent::Down),
        (KeyCode::Home, InputEvent::Home),
        (KeyCode::End, InputEvent::End),
        (KeyCode::PageUp, InputEvent::PageUp),
        (KeyCode::PageDown, InputEvent::PageDown),
        (KeyCode::Enter, InputEvent::Confirm),
        (KeyCode::Escape, InputEvent::Cancel),
        (KeyCode::Tab, InputEvent::Tab),
        (KeyCode::Backspace, InputEvent::Backspace),
        (KeyCode::Delete, InputEvent::Delete),
        (KeyCode::BrowserBack, InputEvent::Cancel),
        (KeyCode::KeyJ, InputEvent::Character('j')),
        (KeyCode::KeyK, InputEvent::Character('k')),
        (KeyCode::Digit1, InputEvent::Character('1')),
        (KeyCode::Digit2, InputEvent::Character('2')),
        (KeyCode::Digit3, InputEvent::Character('3')),
    ];
    for (key, event) in mappings {
        if !keyboard.just_pressed(key) {
            continue;
        }
        if lifecycle_text_focused
            && !matches!(key, KeyCode::Enter | KeyCode::Escape | KeyCode::BrowserBack)
        {
            continue;
        }
        if key == KeyCode::BrowserBack {
            if console_focus.suppress_next_back {
                console_focus.suppress_next_back = false;
                continue;
            }
            if console_focus.active || lifecycle_text_focused {
                continue;
            }
        }
        if navigation.current_screen == Some(ScreenId::Lifecycle) {
            lifecycle_queue.0.push(event);
        } else {
            gameplay_queue.0.push(event);
        }
    }
}

// Pointer/touch activation selects the exact button index before confirming.
// Replaying Home + Down is incorrect for screens whose selectable range starts
// above zero (for example, the Appearance tab in character creation).
pub(crate) fn queue_choice_activation(queue: &mut Vec<InputEvent>, index: usize) {
    queue.push(InputEvent::SetSelection(index));
    queue.push(InputEvent::Confirm);
}

fn queue_button_activation(
    activation: On<Activate>,
    touches: Res<Touches>,
    scroll_state: ResMut<TouchScrollState>,
    manual_buttons: Query<(), With<UiManualActivation>>,
    mut activations: MessageWriter<UiButtonActivation>,
) {
    let button = activation.event_target();
    if manual_buttons.contains(button) || scroll_state.should_suppress_activation(button, &touches)
    {
        return;
    }
    activations.write(UiButtonActivation(button));
}

fn choice_button_input(
    mut activations: MessageReader<UiButtonActivation>,
    choices: Query<(&ChoiceButton, Option<&UiTabButton>)>,
    mut navigation: ResMut<NavigationState>,
    mut lifecycle_queue: ResMut<SemanticInputQueue>,
    mut gameplay_queue: ResMut<GameplayInputQueue>,
) {
    for activation in activations.read() {
        let Ok((choice, tab)) = choices.get(activation.0) else {
            continue;
        };
        if let Some(tab) = tab {
            match navigation.current_screen {
                Some(ScreenId::Options | ScreenId::Character) => {
                    gameplay_queue.0.push(InputEvent::SelectTab(tab.index));
                }
                Some(ScreenId::Lifecycle) => {
                    lifecycle_queue.0.push(InputEvent::SelectTab(tab.index));
                }
                _ => {}
            }
            continue;
        }

        navigation.selected = choice.index;
        let queue = if navigation.current_screen == Some(ScreenId::Lifecycle) {
            &mut lifecycle_queue.0
        } else {
            &mut gameplay_queue.0
        };
        queue_choice_activation(queue, choice.index);
    }
}

#[allow(clippy::type_complexity)] // For interaction_query
fn contextual_touch_input(
    mut activations: MessageReader<UiButtonActivation>,
    interaction_query: Query<(
        Entity,
        Option<&LifecycleTextField>,
        Option<&ContextualConsoleInput>,
        Option<&ContextualConsoleTab>,
        Option<&UiMenuButton>,
    )>,
    mut navigation: ResMut<NavigationState>,
    mut input_focus: ResMut<InputFocus>,
    mut console_focus: ResMut<ConsoleTextInputFocus>,
    mut gameplay_queue: ResMut<GameplayInputQueue>,
) {
    for activation in activations.read() {
        let Ok((entity, field, console, tab, menu_button)) = interaction_query.get(activation.0)
        else {
            continue;
        };
        if let Some(field) = field {
            if navigation.current_screen != Some(ScreenId::Lifecycle) {
                continue;
            }
            input_focus.set(entity, FocusCause::Pressed);
            navigation.selected = field.index;
            console_focus.active = false;
            console_focus.suppress_next_back = false;
        } else if console.is_some() {
            if navigation.current_screen == Some(ScreenId::Console) {
                console_focus.active = true;
                console_focus.suppress_next_back = false;
            }
        } else if menu_button.is_some() && menu_button_screen_active(navigation.current_screen) {
            gameplay_queue.0.push(InputEvent::OpenSecondaryNavigation);
        } else if tab.is_some() && navigation.current_screen == Some(ScreenId::Console) {
            gameplay_queue.0.push(InputEvent::Tab);
        }
    }
}

fn organize_action_button_groups(
    mut commands: Commands,
    parents: Query<(
        Entity,
        &Children,
        Option<&UiActionButtonGroup>,
        Option<&UiActionButtonStack>,
    )>,
    action_buttons: Query<&Node, With<UiStackedActionButton>>,
    action_groups: Query<&Children, With<UiActionButtonGroup>>,
    action_stacks: Query<(), With<UiActionButtonStack>>,
) {
    for (parent, children, is_action_group, is_action_stack) in &parents {
        if is_action_group.is_some() || is_action_stack.is_some() {
            continue;
        }

        let buttons = children
            .iter()
            .filter(|entity| {
                action_buttons
                    .get(*entity)
                    .is_ok_and(|node| !matches!(node.position_type, PositionType::Absolute))
            })
            .collect::<Vec<_>>();
        if buttons.is_empty() {
            continue;
        }

        let existing_stack = children
            .iter()
            .find_map(|entity| action_groups.get(entity).ok())
            .and_then(|group_children| {
                group_children
                    .iter()
                    .find(|entity| action_stacks.contains(*entity))
            });
        let stack = existing_stack.unwrap_or_else(|| {
            spawn_action_button_group_nodes(&mut commands, parent, action_button_stack_node()).1
        });

        for button in buttons {
            commands.entity(stack).add_child(button);
        }
    }
}

fn capture_scroll_positions(
    navigation: Res<NavigationState>,
    panels: Query<(Entity, &ScrollPosition), With<TouchScrollablePanel>>,
    mut memory: ResMut<ScrollPositionMemory>,
) {
    let Some(screen) = navigation.current_screen else {
        return;
    };
    let mut current = panels
        .iter()
        .map(|(entity, position)| (entity, position.0))
        .collect::<Vec<_>>();
    current.sort_by_key(|(entity, _)| entity.to_bits());

    let snapshot = memory.screens.entry(screen).or_default();
    snapshot.panel_entities = current.iter().map(|(entity, _)| *entity).collect();
    snapshot.positions = current.iter().map(|(_, position)| *position).collect();
}

fn restore_rebuilt_scroll_positions(
    navigation: Res<NavigationState>,
    mut memory: ResMut<ScrollPositionMemory>,
    mut panels: Query<(Entity, &mut ScrollPosition), With<TouchScrollablePanel>>,
) {
    let Some(screen) = navigation.current_screen else {
        return;
    };
    let mut current = panels.iter_mut().collect::<Vec<_>>();
    current.sort_by_key(|(entity, _)| entity.to_bits());
    let current_entities = current
        .iter()
        .map(|(entity, _)| *entity)
        .collect::<Vec<_>>();

    let snapshot = memory.screens.entry(screen).or_default();
    if snapshot.panel_entities == current_entities {
        return;
    }

    let mut current_positions = current
        .iter()
        .map(|(_, position)| position.0)
        .collect::<Vec<_>>();
    if snapshot.positions.is_empty() {
        snapshot.positions = current_positions.clone();
    } else {
        restore_cached_scroll_positions(&snapshot.positions, &mut current_positions);
    }

    for ((_, mut position), restored) in current.into_iter().zip(current_positions.iter().copied())
    {
        position.0 = restored;
    }
    snapshot.panel_entities = current_entities;
}

pub(crate) const UI_GOTHIC_SCROLLBAR_TRACK_WIDTH_PX: f32 = 18.0;
const UI_GOTHIC_SCROLLBAR_THUMB_WIDTH_PX: f32 = 24.0;
const UI_GOTHIC_SCROLLBAR_THUMB_HEIGHT_PX: f32 = 44.0;
const UI_GOTHIC_SCROLLBAR_RIGHT_INSET_PX: f32 = 2.0;
const UI_GOTHIC_SCROLLBAR_VERTICAL_INSET_PX: f32 = 4.0;

fn gothic_scrollbar_max_scroll(panel: &ComputedNode) -> f32 {
    // Mirror Taffy's scroll_height calculation used by Bevy's UI layout.
    // The scrollable overflow starts at the padding-box scroll origin, so the
    // reachable range includes border and horizontal-scrollbar contributions.
    let scrollbar_height = panel.scrollbar_size.y.min(panel.size.y);
    let border_height = panel.border.min_inset.y + panel.border.max_inset.y;
    ((panel.content_size.y + scrollbar_height - panel.size.y + border_height).max(0.0)
        * panel.inverse_scale_factor)
        .max(0.0)
}

fn gothic_scrollbar_pointer_progress(
    track: &ComputedNode,
    transform: UiGlobalTransform,
    thumb: &ComputedNode,
    physical_position: Vec2,
) -> Option<f32> {
    let normalized = track.normalize_point(transform, physical_position)?;
    let track_height = track.size.y * track.inverse_scale_factor;
    let thumb_height = thumb.size.y * thumb.inverse_scale_factor;
    let travel = track_height - thumb_height;
    if travel <= f32::EPSILON {
        return Some(0.0);
    }
    let thumb_top = ((normalized.y + 0.5) * track_height - thumb_height * 0.5).clamp(0.0, travel);
    Some((thumb_top / travel).clamp(0.0, 1.0))
}

fn mount_gothic_scrollbars(
    mut commands: Commands,
    panels: Query<Entity, With<TouchScrollablePanel>>,
    tracks: Query<&UiGothicScrollbarTrack>,
) {
    for panel in &panels {
        // Content refreshes intentionally despawn every direct child of some
        // retained scroll panels. Reconcile against the actual track entity,
        // not a marker on the panel that can outlive the track it once owned.
        if tracks.iter().any(|track| track.panel == panel) {
            continue;
        }

        // Sprites are layered over restrained Gothic-toned geometry. The
        // fallback remains visible if an image cannot be resolved, while the
        // recessed rail and bronze thumb show through transparent sprite detail.
        let thumb = commands
            .spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(-3.0),
                    top: px(0.0),
                    width: px(UI_GOTHIC_SCROLLBAR_THUMB_WIDTH_PX),
                    height: px(UI_GOTHIC_SCROLLBAR_THUMB_HEIGHT_PX),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.28, 0.22, 0.14, 0.86)),
                BorderColor::all(Color::srgba(0.72, 0.59, 0.39, 0.92)),
            ))
            .id();
        let track = commands
            .spawn((
                UiGothicScrollbarTrack { panel, thumb },
                IgnoreScroll(BVec2::TRUE),
                ZIndex(20),
                Node {
                    position_type: PositionType::Absolute,
                    right: px(UI_GOTHIC_SCROLLBAR_RIGHT_INSET_PX),
                    top: px(UI_GOTHIC_SCROLLBAR_VERTICAL_INSET_PX),
                    bottom: px(UI_GOTHIC_SCROLLBAR_VERTICAL_INSET_PX),
                    width: px(UI_GOTHIC_SCROLLBAR_TRACK_WIDTH_PX),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.035, 0.03, 0.025, 0.88)),
                BorderColor::all(Color::srgba(0.42, 0.34, 0.23, 0.9)),
            ))
            .id();
        commands
            .entity(thumb)
            .insert(UiGothicScrollbarThumb { track });
        commands.entity(track).add_child(thumb);
        commands.entity(panel).add_child(track);
    }
}

fn apply_gothic_scrollbar_drag(
    active: ActiveGothicScrollbarDrag,
    pointer_y: f32,
    panel: &ComputedNode,
    track: &ComputedNode,
    thumb: &ComputedNode,
    scroll: &mut ScrollPosition,
) {
    let max_scroll = gothic_scrollbar_max_scroll(panel);
    let track_height = track.size.y * track.inverse_scale_factor;
    let thumb_height = thumb.size.y * thumb.inverse_scale_factor;
    let thumb_travel = track_height - thumb_height;
    if max_scroll <= 0.0 || thumb_travel <= f32::EPSILON {
        return;
    }
    let scroll_per_logical_pixel = max_scroll / thumb_travel;
    scroll.0.y = (active.start_scroll_y + (pointer_y - active.start_y) * scroll_per_logical_pixel)
        .clamp(0.0, max_scroll);
}

#[derive(SystemParam)]
struct GothicScrollbarPointerQueries<'w, 's> {
    tracks: Query<
        'w,
        's,
        (
            Entity,
            &'static UiGothicScrollbarTrack,
            &'static ComputedNode,
            &'static UiGlobalTransform,
            &'static Visibility,
        ),
    >,
    thumbs: Query<
        'w,
        's,
        (
            Entity,
            &'static UiGothicScrollbarThumb,
            &'static ComputedNode,
            &'static UiGlobalTransform,
        ),
    >,
    panels: Query<'w, 's, &'static ComputedNode, With<TouchScrollablePanel>>,
    scroll_positions: Query<'w, 's, &'static mut ScrollPosition, With<TouchScrollablePanel>>,
}

fn gothic_scrollbar_pointer_input(
    touches: Res<Touches>,
    mouse: Res<ButtonInput<MouseButton>>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut state: ResMut<GothicScrollbarDragState>,
    mut queries: GothicScrollbarPointerQueries,
) {
    let scale_factor = window.scale_factor();

    for touch in touches.iter_just_pressed() {
        let physical_position = physical_touch_position(touch.position(), scale_factor);
        let Some((track_entity, track, track_node, track_transform, _)) = queries
            .tracks
            .iter()
            .find(|(_, _, computed, transform, visibility)| {
                *visibility != Visibility::Hidden
                    && computed.contains_point(**transform, physical_position)
            })
        else {
            continue;
        };
        let Ok(panel_node) = queries.panels.get(track.panel) else {
            continue;
        };
        let Ok((thumb_entity, thumb, thumb_node, thumb_transform)) =
            queries.thumbs.get(track.thumb)
        else {
            continue;
        };
        let Ok(scroll) = queries.scroll_positions.get(track.panel) else {
            continue;
        };

        if thumb_node.contains_point(*thumb_transform, physical_position) {
            state.touch = Some((
                touch.id(),
                ActiveGothicScrollbarDrag {
                    panel: track.panel,
                    track: track_entity,
                    thumb: thumb_entity,
                    start_y: touch.position().y,
                    start_scroll_y: scroll.0.y,
                },
            ));
        } else if thumb.track == track_entity {
            if let Some(progress) = gothic_scrollbar_pointer_progress(
                track_node,
                *track_transform,
                thumb_node,
                physical_position,
            ) {
                if let Ok(mut scroll) = queries.scroll_positions.get_mut(track.panel) {
                    scroll.0.y = gothic_scrollbar_max_scroll(panel_node) * progress;
                }
            }
        }
    }

    if mouse.just_pressed(MouseButton::Left) {
        if let Some(cursor_position) = window.cursor_position() {
            let physical_position = physical_touch_position(cursor_position, scale_factor);
            if let Some((track_entity, track, track_node, track_transform, _)) = queries
                .tracks
                .iter()
                .find(|(_, _, computed, transform, visibility)| {
                    *visibility != Visibility::Hidden
                        && computed.contains_point(**transform, physical_position)
                })
            {
                if let (Ok(panel_node), Ok((thumb_entity, thumb, thumb_node, thumb_transform))) = (
                    queries.panels.get(track.panel),
                    queries.thumbs.get(track.thumb),
                ) {
                    if thumb_node.contains_point(*thumb_transform, physical_position) {
                        if let Ok(scroll) = queries.scroll_positions.get(track.panel) {
                            state.mouse = Some(ActiveGothicScrollbarDrag {
                                panel: track.panel,
                                track: track_entity,
                                thumb: thumb_entity,
                                start_y: cursor_position.y,
                                start_scroll_y: scroll.0.y,
                            });
                        }
                    } else if thumb.track == track_entity {
                        if let Some(progress) = gothic_scrollbar_pointer_progress(
                            track_node,
                            *track_transform,
                            thumb_node,
                            physical_position,
                        ) {
                            if let Ok(mut scroll) = queries.scroll_positions.get_mut(track.panel) {
                                scroll.0.y = gothic_scrollbar_max_scroll(panel_node) * progress;
                            }
                        }
                    }
                }
            }
        }
    }

    if let Some((touch_id, active)) = state.touch {
        if let Some(touch) = touches.iter().find(|touch| touch.id() == touch_id) {
            if let (
                Ok(panel_node),
                Ok((_, track, track_node, _, visibility)),
                Ok((_, _, thumb_node, _)),
                Ok(mut scroll),
            ) = (
                queries.panels.get(active.panel),
                queries.tracks.get(active.track),
                queries.thumbs.get(active.thumb),
                queries.scroll_positions.get_mut(active.panel),
            ) {
                if *visibility != Visibility::Hidden && track.panel == active.panel {
                    apply_gothic_scrollbar_drag(
                        active,
                        touch.position().y,
                        panel_node,
                        track_node,
                        thumb_node,
                        &mut scroll,
                    );
                }
            }
        } else if touches.just_released(touch_id) || touches.just_canceled(touch_id) {
            state.touch = None;
        }
    }

    if let Some(active) = state.mouse {
        if mouse.pressed(MouseButton::Left) {
            if let Some(cursor_position) = window.cursor_position() {
                if let (
                    Ok(panel_node),
                    Ok((_, track, track_node, _, visibility)),
                    Ok((_, _, thumb_node, _)),
                    Ok(mut scroll),
                ) = (
                    queries.panels.get(active.panel),
                    queries.tracks.get(active.track),
                    queries.thumbs.get(active.thumb),
                    queries.scroll_positions.get_mut(active.panel),
                ) {
                    if *visibility != Visibility::Hidden && track.panel == active.panel {
                        apply_gothic_scrollbar_drag(
                            active,
                            cursor_position.y,
                            panel_node,
                            track_node,
                            thumb_node,
                            &mut scroll,
                        );
                    }
                }
            } else {
                state.mouse = None;
            }
        } else {
            state.mouse = None;
        }
    }
}

type GothicScrollbarPanelData = (&'static ComputedNode, &'static ScrollPosition);
type GothicScrollbarPanelFilter = (With<TouchScrollablePanel>, Without<UiGothicScrollbarThumb>);

fn sync_gothic_scrollbars(
    panels: Query<GothicScrollbarPanelData, GothicScrollbarPanelFilter>,
    mut tracks: Query<
        (&UiGothicScrollbarTrack, &ComputedNode, &mut Visibility),
        Without<UiGothicScrollbarThumb>,
    >,
    mut thumbs: Query<(&mut ComputedNode, &mut Node), With<UiGothicScrollbarThumb>>,
) {
    for (track, track_node, mut visibility) in &mut tracks {
        let (Ok((panel_node, scroll)), Ok((mut thumb_node, mut thumb_layout))) =
            (panels.get(track.panel), thumbs.get_mut(track.thumb))
        else {
            continue;
        };
        let max_scroll = gothic_scrollbar_max_scroll(panel_node);
        let track_height = track_node.size.y * track_node.inverse_scale_factor;

        // Taffy may omit scrollbar geometry when it decides no native gutter is
        // needed. Our custom track still follows the actual scroll range, so
        // treat the native gutter as an enhancement rather than a visibility gate.
        let viewport_height = panel_node
            .vertical_scrollbar()
            .map(|(gutter, _)| gutter.size().y)
            .filter(|height| height.is_finite() && *height > 0.0)
            .unwrap_or_else(|| panel_node.content_box().height().max(0.0));
        let content_height = panel_node.content_size.y.max(f32::EPSILON);
        let thumb_ratio = (viewport_height / content_height).clamp(0.0, 1.0);
        let minimum_thumb_height = UI_GOTHIC_SCROLLBAR_THUMB_HEIGHT_PX.min(track_height);
        let thumb_height = (track_height * thumb_ratio).clamp(minimum_thumb_height, track_height);
        let thumb_height_physical = thumb_height / thumb_node.inverse_scale_factor;
        thumb_node.size.y = thumb_height_physical;
        thumb_node.unrounded_size.y = thumb_height_physical;
        thumb_layout.height = px(thumb_height);
        let thumb_travel = track_height - thumb_height;

        if max_scroll <= 0.5 || thumb_travel <= f32::EPSILON {
            if *visibility != Visibility::Hidden {
                *visibility = Visibility::Hidden;
            }
            if thumb_layout.top != px(0.0) {
                thumb_layout.top = px(0.0);
            }
            continue;
        }
        if *visibility != Visibility::Inherited {
            *visibility = Visibility::Inherited;
        }
        let progress = (scroll.0.y / max_scroll).clamp(0.0, 1.0);
        let top = px(progress * thumb_travel);
        if thumb_layout.top != top {
            thumb_layout.top = top;
        }
    }
}

#[derive(SystemParam)]
struct TouchScrollQueries<'w, 's> {
    panels: Query<
        'w,
        's,
        (Entity, &'static ComputedNode, &'static UiGlobalTransform),
        With<TouchScrollablePanel>,
    >,
    scroll_positions: Query<'w, 's, &'static mut ScrollPosition, With<TouchScrollablePanel>>,
    buttons:
        Query<'w, 's, (Entity, &'static ComputedNode, &'static UiGlobalTransform), With<Button>>,
    scrollbars: Query<
        'w,
        's,
        (
            &'static ComputedNode,
            &'static UiGlobalTransform,
            &'static Visibility,
        ),
        With<UiGothicScrollbarTrack>,
    >,
}

fn touch_scroll(
    touches: Res<Touches>,
    mut mouse_wheel: MessageReader<MouseWheel>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut state: ResMut<TouchScrollState>,
    mut queries: TouchScrollQueries,
) {
    if let Some(cursor_position) = window.cursor_position() {
        let physical_cursor = physical_touch_position(cursor_position, window.scale_factor());
        let wheel_delta: f32 = mouse_wheel.read().map(|event| event.y).sum();
        if wheel_delta != 0.0 {
            for (entity, computed, transform) in &queries.panels {
                if computed.contains_point(*transform, physical_cursor) {
                    if let Ok(mut scroll) = queries.scroll_positions.get_mut(entity) {
                        let max_scroll = gothic_scrollbar_max_scroll(computed);
                        scroll.0.y = (scroll.0.y - wheel_delta * 48.0).clamp(0.0, max_scroll);
                    }
                    break;
                }
            }
        }
    } else {
        mouse_wheel.clear();
    }

    for touch in touches.iter_just_pressed() {
        let physical_position = physical_touch_position(touch.position(), window.scale_factor());
        if queries
            .scrollbars
            .iter()
            .any(|(computed, transform, visibility)| {
                *visibility != Visibility::Hidden
                    && computed.contains_point(*transform, physical_position)
            })
        {
            continue;
        }
        let panel = queries
            .panels
            .iter()
            .find(|(_, computed, transform)| {
                computed.contains_point(**transform, physical_position)
            })
            .map(|(entity, _, _)| entity);
        let Some(panel) = panel else {
            continue;
        };
        let button = queries
            .buttons
            .iter()
            .find(|(_, computed, transform)| {
                computed.contains_point(**transform, physical_position)
            })
            .map(|(entity, _, _)| entity);
        state.active = Some(ActiveTouchScroll {
            id: touch.id(),
            panel,
            start: touch.position(),
            last: touch.position(),
            button,
            dragging: false,
        });
    }

    let Some(mut active) = state.active else {
        return;
    };
    if let Some(position) = touches
        .iter()
        .find(|touch| touch.id() == active.id)
        .map(|touch| touch.position())
    {
        let crossed_drag_threshold =
            !active.dragging && touch_scroll_dragged(active.start, position);
        if crossed_drag_threshold {
            active.dragging = true;
        }
        if active.dragging {
            // Apply the full movement once dragging starts so the threshold
            // distance does not feel like lost input.
            let delta = if crossed_drag_threshold {
                position - active.start
            } else {
                position - active.last
            };
            if let (Ok(mut scroll), Ok((_, panel, _))) = (
                queries.scroll_positions.get_mut(active.panel),
                queries.panels.get(active.panel),
            ) {
                let max_scroll = gothic_scrollbar_max_scroll(panel);
                scroll.0.y = (scroll.0.y - delta.y).clamp(0.0, max_scroll);
            }
        }
        active.last = position;
        state.active = Some(active);
    } else if touches.just_released(active.id) || touches.just_canceled(active.id) {
        state.active = None;
    }
}

#[cfg(not(target_os = "android"))]
fn sync_ime_window(
    input_focus: Res<InputFocus>,
    editable_texts: Query<(), With<EditableText>>,
    console_focus: Res<ConsoleTextInputFocus>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    let Some(mut window) = windows.iter_mut().next() else {
        return;
    };
    let native_editable_focused = input_focus
        .get()
        .is_some_and(|entity| editable_texts.contains(entity));
    window.ime_enabled = console_focus.active || native_editable_focused;
}

#[cfg(target_os = "android")]
fn sync_ime_window() {}

fn sync_lifecycle_field_visuals(
    input_focus: Res<InputFocus>,
    navigation: Res<NavigationState>,
    mut fields: Query<(
        Entity,
        &LifecycleTextField,
        &mut BorderColor,
        &mut BackgroundColor,
    )>,
) {
    let focused = input_focus
        .get()
        .filter(|entity| fields.get(*entity).is_ok());
    let lifecycle_active = navigation.current_screen == Some(ScreenId::Lifecycle);

    for (entity, field, mut border, mut background) in &mut fields {
        let selected = lifecycle_active && navigation.selected == field.index;
        border.set_all(if focused == Some(entity) || selected {
            THEME_ACCENT
        } else {
            THEME_MUTED
        });
        *background = BackgroundColor(THEME_PANEL_ALT);
    }
}

#[cfg(test)]
#[path = "../tests/unit/bevy_presentation.rs"]
mod tests;
