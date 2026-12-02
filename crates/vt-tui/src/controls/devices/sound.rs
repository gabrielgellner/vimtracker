//! The Sound page: a sound track's is a rack of four devices, its machine, its filter, its output
//! and how it plays its notes, each with a grid of its own (the track pages study,
//! `docs/designs/track-pages.md`, §2.1). A group's, a return's and the master's is the same Output
//! with holes where they lack a setting (§2.3). What feeds a group or a return is drawn under it,
//! but has nothing for the cursor, so it isn't one of the page's devices.

use vt_model::action::TrackControl;
use vt_model::grid::GRID_ROWS;
use vt_model::song::{Machine, Track, TrackKind};

use super::{DEVICE_COLUMNS, DeviceSpec, DeviceWidth, TITLE_PLACES};
use crate::controls::{Control, base};

/// The Sound page's devices, top to bottom: on a sound track its machine, its filter, its output
/// and how it plays, each a full-width device, the four filling the rows inside the keyboard's
/// box, as the FX page's slots do. A machine with more settings than a device holds, as 4-op's
/// operators are, has devices of them after its own, and the page goes down by whole devices to
/// keep the cursor's in view. A group, a return and the master have only their output.
pub(super) fn devices(track: &Track) -> Vec<DeviceSpec> {
    let output: &[&[Control]] = match track.kind {
        TrackKind::Sound => &OUTPUT,
        TrackKind::Group(_) => &GROUP_OUTPUT,
        TrackKind::ReturnA | TrackKind::ReturnB => &RETURN_OUTPUT,
        TrackKind::Master => &MASTER_OUTPUT,
    };
    if !track.is_sound() {
        return vec![device("Output", [], output)];
    }
    let mut devices = vec![machine(track.machine)];
    devices.extend(
        track.machine.operators().into_iter().map(|(name, grid)| {
            DeviceSpec::new(name, [None; TITLE_PLACES], grid, Control::Setting)
        }),
    );
    devices.extend([
        device(
            "Filter",
            [Some(Control::FilterType), Some(Control::FilterMode)],
            &FILTER,
        ),
        device("Output", [], output),
        // A synth's whether its oscillators start again on each note, as a sampler's sample does
        // anyway, then how the notes join and which of them glide.
        match track.machine {
            Machine::Sampler | Machine::Looper => device(
                "Play",
                PLAY_TITLE,
                &[
                    PLAY[0],
                    PLAY[1],
                    PLAY[2],
                    &[Control::VoiceMode, Control::GlideMode],
                ],
            ),
            Machine::Plaits(_) => device(
                "Play",
                PLAY_TITLE,
                &[
                    PLAY[0],
                    PLAY[1],
                    PLAY[2],
                    &[Control::Phase, Control::VoiceMode, Control::GlideMode],
                ],
            ),
        },
    ]);
    devices
}

/// The filter's settings, in columns: the filter itself, its punch and `Safe` beside `Res` with
/// `Key track` under them, then the utility filter's two cuts.
const FILTER: [&[Control]; 3] = [
    &[
        base(TrackControl::Cutoff),
        base(TrackControl::Resonance),
        base(TrackControl::Drive),
    ],
    &[base(TrackControl::Punch), Control::Safe, Control::KeyTrack],
    &[base(TrackControl::LowCut), base(TrackControl::HighCut)],
];

/// The output's, in the order the signal meets them down each column, with `Trim` before `Level`:
/// its gain, fader and place, then what it sends and the group it goes through, then what it's for,
/// which colours its name wherever it's named.
const OUTPUT: [&[Control]; 3] = [
    &[Control::Trim, Control::Level, base(TrackControl::Pan)],
    &[
        base(TrackControl::SendA),
        base(TrackControl::SendB),
        Control::Group,
    ],
    &[Control::Role],
];

/// A group's output: a sound track's, with a hole where `Group` is, as a group can't be in one.
const GROUP_OUTPUT: [&[Control]; 2] = [
    &[Control::Trim, Control::Level, base(TrackControl::Pan)],
    &[base(TrackControl::SendA), base(TrackControl::SendB)],
];

/// A return's: its gain, fader and place, with holes where the sends and `Group` are, as a return
/// goes only to the master.
const RETURN_OUTPUT: [&[Control]; 1] = [&[Control::Trim, Control::Level, base(TrackControl::Pan)]];

/// The master's: its gain and fader, with a hole where `Pan` is, then the song's limiter and how
/// it sums what reaches it. Down the first column it reads as the master plays: `Trim`, its slots,
/// `Level`, then the limiter; `Sum` is how what comes in was added up before all of them.
const MASTER_OUTPUT: [&[Control]; 2] = [
    &[Control::Trim, Control::Level],
    &[Control::Limiter, Control::Sum],
];

/// The Play device's title: how often its steps jump to any row of their phrase, which is how
/// the rows are walked, as the phrase's order is (decision 391), then how far every row's chance
/// to play is moved, which is whether they're played (decision 405), and whether that chance
/// decides each row or each pulse (decision 406), and how they're thinned (decision 479), then
/// its dice loop, how many steps' dice repeat,
/// how often they roll again and how often a step takes another's (decisions 410 and 411), how
/// late every other step lands on top of the groove (decision 420), and last how much quieter a
/// soft note plays than a full one (decision 478), as the grid is full.
const PLAY_TITLE: [Option<Control>; 9] = [
    Some(base(TrackControl::Jump)),
    Some(base(TrackControl::ChanceDelta)),
    Some(base(TrackControl::ChanceTarget)),
    Some(base(TrackControl::Thin)),
    Some(base(TrackControl::DiceLoop)),
    Some(base(TrackControl::DiceMutate)),
    Some(base(TrackControl::DiceJump)),
    Some(base(TrackControl::Swing)),
    Some(base(TrackControl::VelocityRange)),
];

/// How it plays its notes: their pitch and how they join and end, then the steps' timing, then
/// what cuts them off, and how much louder or softer and how much nearer the grid than written
/// they play. A synth's has its `Phase` after them, and every sound's its `Mode` and its
/// `Glide mode`, in the fourth column as `Glide`'s is full.
const PLAY: [&[Control]; 3] = [
    &[
        base(TrackControl::Pitch),
        Control::Glide,
        Control::GateLength,
    ],
    &[Control::Speed, Control::Groove, Control::Reset],
    &[
        Control::Choke,
        base(TrackControl::VelocityDelta),
        base(TrackControl::Quantise),
    ],
];

/// The machine's device: the machine in its title, and its type after it, the sample a sampler
/// plays or a synth's setting that gives it its character, then its settings in its own grid. A
/// sampler's has the sample's own `Tune` and `Cents` down the column after its own, which aren't
/// the track's settings but the sample's.
fn machine(machine: Machine) -> DeviceSpec {
    let kind = match machine {
        Machine::Sampler => Some(Control::Sample),
        Machine::Looper => None,
        Machine::Plaits(_) => machine.type_param().map(Control::Setting),
    };
    let mut device = DeviceSpec::new(
        "Machine",
        std::array::from_fn(|at| match at {
            0 => Some(Control::Machine),
            1 => kind,
            _ => None,
        }),
        machine.grid(),
        Control::Setting,
    );
    if machine == Machine::Sampler {
        device.grid[0][SAMPLE_TUNING_COLUMN] = Some(Control::Tune);
        device.grid[1][SAMPLE_TUNING_COLUMN] = Some(Control::Cents);
    }
    // A Looper's own is how long a new loop records, the track's as `Reset` is (#289).
    if machine == Machine::Looper {
        device.grid[0][0] = Some(Control::LoopLength);
    }
    device
}

/// The column of a sampler's Machine that has the sample's `Tune` and `Cents`, after `Start` and
/// `Length`'s.
const SAMPLE_TUNING_COLUMN: usize = 2;

/// A device of the track's own settings, with these title controls over its first columns and
/// these columns of settings, each from the top.
fn device<const TITLE: usize>(
    identity: &str,
    title: [Option<Control>; TITLE],
    columns: &[&[Control]],
) -> DeviceSpec {
    let mut grid = [[None; DEVICE_COLUMNS]; GRID_ROWS];
    for (column, controls) in columns.iter().enumerate() {
        for (row, control) in controls.iter().enumerate() {
            grid[row][column] = Some(*control);
        }
    }
    DeviceSpec {
        identity: identity.to_owned(),
        switchable: false,
        width: DeviceWidth::Full,
        title: std::array::from_fn(|at| title.get(at).copied().flatten()),
        grid,
        second: None,
        turned: false,
    }
}
