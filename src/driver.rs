//! Real-time driver for live mode.
//!
//! Turns elapsed wall-clock time into engine steps and records every step's signals.
//! Knows nothing about the GUI and never reads a clock. Elapsed time is passed in.

use std::collections::VecDeque;
use std::time::Duration;

use crate::engine::Engine;
use crate::node::ParamChange;
use crate::nodes::NodeSpec;
use crate::signal::Signal;

/// At most this much simulated time per `advance` call. Time beyond it is dropped, so a stall
/// slows the simulation down briefly instead of making it catch up (and stall further).
pub const MAX_CATCH_UP: Duration = Duration::from_millis(100);

/// The signal table after one step.
#[derive(Debug, Clone)]
pub struct Sample {
    /// Index of the step that produced these values (0 for the first step).
    pub step_index: u64,
    /// All output signals, in the engine's signal-table layout.
    pub signals: Vec<Signal>,
}

pub struct LiveDriver {
    engine: Engine,
    dt: Duration,
    accumulator: Duration,
    paused: bool,
    history: VecDeque<Sample>,
    /// Maximum number of samples kept; the oldest are dropped beyond it.
    history_capacity: usize,
    /// Step cap per `advance` call, `MAX_CATCH_UP / dt`. Fixed, so computed once.
    max_steps_per_advance: usize,
    /// Index of the first step whose outputs were not all finite. Set once the simulation
    /// has diverged, and then it stays paused.
    diverged_at: Option<u64>,
}

impl LiveDriver {
    /// Drives `engine`, keeping `history_window` of simulated time in the history. Starts
    /// running (not paused).
    pub fn new(engine: Engine, history_window: Duration) -> Self {
        let dt = Duration::from_secs_f64(engine.dt());
        LiveDriver {
            engine,
            dt,
            accumulator: Duration::ZERO,
            paused: false,
            history: VecDeque::new(),
            // Integer division on nanoseconds, so there are no rounding surprises from f64.
            history_capacity: steps_in(history_window, dt),
            max_steps_per_advance: steps_in(MAX_CATCH_UP, dt),
            diverged_at: None,
        }
    }

    /// Adds `elapsed` wall-clock time and runs every whole step it covers, at most
    /// `MAX_CATCH_UP` worth. Returns the number of steps run. Does nothing while paused.
    pub fn advance(&mut self, elapsed: Duration) -> usize {
        if self.paused {
            return 0;
        }

        self.accumulator += elapsed;
        let mut steps_run = 0;

        while self.accumulator >= self.dt && steps_run < self.max_steps_per_advance {
            // Read the index before stepping, because step() increments it at the end.
            let step_index = self.engine.step_index();
            self.engine.step();

            // An infinite or NaN output never recovers and can't be plotted, so stop here
            // and keep that step out of the history.
            if !self.engine.signals().iter().all(Signal::is_finite) {
                self.diverged_at = Some(step_index);
                self.pause();
                return steps_run + 1;
            }
            self.record(step_index);

            self.accumulator -= self.dt;
            steps_run += 1;
        }

        // Stopped by the cap, so drop the excess instead of catching up later.
        if steps_run == self.max_steps_per_advance {
            self.accumulator = Duration::ZERO;
        }

        steps_run
    }

    /// Appends the current signal table as the sample for `step_index`, dropping the oldest
    /// sample beyond the history capacity.
    fn record(&mut self, step_index: u64) {
        self.history.push_back(Sample {
            step_index,
            signals: self.engine.signals().to_vec(),
        });
        if self.history.len() > self.history_capacity {
            self.history.pop_front();
        }
    }

    /// Stops stepping. Time accumulated so far is discarded, so resuming does not jump ahead.
    pub fn pause(&mut self) {
        self.paused = true;
        self.accumulator = Duration::ZERO;
    }

    /// Continues stepping, unless the simulation has diverged. Then only a new engine helps.
    pub fn resume(&mut self) {
        if self.diverged_at.is_none() {
            self.paused = false;
        }
    }

    /// Simulated time of the step that diverged, if one did.
    pub fn diverged_at(&self) -> Option<f64> {
        self.diverged_at
            .map(|step_index| step_index as f64 * self.engine.dt())
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    /// Recorded samples, oldest first.
    pub fn history(&self) -> &VecDeque<Sample> {
        &self.history
    }

    /// The recorded values of output `port` of `node`, as (simulated time, value), oldest first.
    pub fn history_of(&self, node: usize, port: usize) -> impl Iterator<Item = (f64, Signal)> + '_ {
        let index = self.engine.signal_index(node, port);
        let dt = self.engine.dt();
        self.history
            .iter()
            .map(move |sample| (sample.step_index as f64 * dt, sample.signals[index]))
    }

    /// Simulated time in seconds at which the next step runs.
    pub fn time(&self) -> f64 {
        self.engine.step_index() as f64 * self.engine.dt()
    }

    /// Changes a node's parameters while running. Calls happen between `advance` calls, which
    /// is always a step boundary.
    pub fn set_params(&mut self, node: usize, spec: &NodeSpec) -> ParamChange {
        self.engine.set_params(node, spec)
    }

    /// Replaces the engine after a structural edit. The history and the accumulator start
    /// fresh, since the old samples belong to a different graph, and the new engine runs.
    pub fn replace_engine(&mut self, engine: Engine) {
        self.engine = engine;
        self.accumulator = Duration::ZERO;
        self.history.clear();
        self.diverged_at = None;
        self.paused = false;
    }
}

/// How many whole steps of length `dt` fit into `span`.
fn steps_in(span: Duration, dt: Duration) -> usize {
    (span.as_nanos() / dt.as_nanos()) as usize
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{Connection, Graph};
    use crate::nodes::AnyNode;
    use crate::nodes::source::{Source, SourceParams};
    use crate::validator::validate;

    const DT: f64 = 0.01;
    const WINDOW: Duration = Duration::from_millis(50); // 5 steps

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    /// A single Source that steps from 0 to 1 at 0.02 s, so samples show which step they are.
    fn engine() -> Engine {
        let graph = Graph {
            nodes: vec![AnyNode::Source(Source::new(SourceParams::Step {
                offset: 0.0,
                amplitude: 1.0,
                step_time: 0.02,
            }))],
            connections: Vec::<Connection>::new(),
        };
        Engine::new(validate(graph).expect("valid graph"), DT)
    }

    fn driver() -> LiveDriver {
        LiveDriver::new(engine(), WINDOW)
    }

    fn step_indices(driver: &LiveDriver) -> Vec<u64> {
        driver.history().iter().map(|s| s.step_index).collect()
    }

    // ---- Accumulator ----

    #[test]
    fn less_than_one_step_carries_over() {
        let mut driver = driver();

        assert_eq!(driver.advance(ms(6)), 0);
        assert_eq!(driver.advance(ms(6)), 1); // 12 ms in total
    }

    #[test]
    fn whole_steps_run_at_once() {
        assert_eq!(driver().advance(ms(30)), 3);
    }

    #[test]
    fn uneven_frames_add_up_exactly() {
        // Five 16 ms frames are 80 ms, so exactly 8 steps in total.
        let mut driver = driver();

        let steps: usize = (0..5).map(|_| driver.advance(ms(16))).sum();

        assert_eq!(steps, 8);
    }

    #[test]
    fn catch_up_is_capped_and_the_excess_dropped() {
        let mut driver = driver();

        // After a 1 s stall only MAX_CATCH_UP (100 ms, 10 steps) runs, the rest is dropped.
        assert_eq!(driver.advance(ms(1000)), 10);
        assert_eq!(driver.advance(Duration::ZERO), 0);
    }

    // ---- Pause ----

    #[test]
    fn starts_running() {
        assert!(!driver().is_paused());
    }

    #[test]
    fn paused_driver_ignores_time() {
        let mut driver = driver();
        driver.pause();

        assert!(driver.is_paused());
        assert_eq!(driver.advance(ms(100)), 0);
    }

    #[test]
    fn pausing_clears_the_accumulator() {
        // 6 ms are accumulated before the pause. If they survived it, the 6 ms after
        // resuming would complete a step.
        let mut driver = driver();
        driver.advance(ms(6));
        driver.pause();
        driver.resume();

        assert_eq!(driver.advance(ms(6)), 0);
    }

    // ---- History ----

    #[test]
    fn history_has_one_sample_per_step() {
        let mut driver = driver();
        driver.advance(ms(30));

        assert_eq!(step_indices(&driver), vec![0, 1, 2]);
    }

    #[test]
    fn history_records_the_signal_values() {
        // The Source steps to 1 at 0.02 s, so steps 0 and 1 output 0 and step 2 outputs 1.
        let mut driver = driver();
        driver.advance(ms(30));

        let values: Vec<Signal> = driver.history().iter().map(|s| s.signals[0]).collect();
        assert_eq!(
            values,
            vec![
                Signal::Scalar(0.0),
                Signal::Scalar(0.0),
                Signal::Scalar(1.0)
            ]
        );
    }

    #[test]
    fn history_drops_the_oldest_beyond_its_window() {
        // Window 50 ms = 5 steps; after 8 steps, steps 3 to 7 remain.
        let mut driver = driver();
        driver.advance(ms(80));

        assert_eq!(step_indices(&driver), vec![3, 4, 5, 6, 7]);
    }

    // ---- Structural edits ----

    #[test]
    fn replacing_the_engine_starts_fresh() {
        let mut driver = driver();
        driver.advance(ms(36)); // 3 steps, 6 ms left in the accumulator

        driver.replace_engine(engine());

        assert!(driver.history().is_empty());
        assert_eq!(driver.advance(ms(6)), 0); // the 6 ms were cleared
    }

    // ---- Determinism ----

    #[test]
    fn live_run_records_the_same_values_as_a_headless_run() {
        // Wall-clock time only decides when steps run, never what they compute.
        let mut driver = LiveDriver::new(engine(), ms(1000));
        for frame in [7, 16, 3, 25, 16, 13] {
            driver.advance(ms(frame)); // 80 ms in uneven frames
        }

        let mut headless = engine();
        let expected: Vec<Signal> = (0..8)
            .map(|_| {
                headless.step();
                headless.output(0, Source::OUT_VALUE)
            })
            .collect();

        let live: Vec<Signal> = driver.history().iter().map(|s| s.signals[0]).collect();
        assert_eq!(live, expected);
    }

    // ---- Reading series ----

    #[test]
    fn history_of_one_output_gives_time_and_value_per_step() {
        let mut driver = driver();
        driver.advance(ms(30));

        let series: Vec<(f64, Signal)> = driver.history_of(0, Source::OUT_VALUE).collect();

        assert_eq!(
            series,
            vec![
                (0.0, Signal::Scalar(0.0)),
                (0.01, Signal::Scalar(0.0)),
                (0.02, Signal::Scalar(1.0)),
            ]
        );
    }

    #[test]
    fn time_is_the_simulated_time_of_the_next_step() {
        let mut driver = driver();
        driver.advance(ms(30));

        assert!(
            (driver.time() - 0.03).abs() < 1e-12,
            "time = {}",
            driver.time()
        );
    }

    // ---- Live parameter changes ----

    #[test]
    fn live_parameter_change_shows_up_in_the_next_steps() {
        // Constant source 2.0 changed to 7.0 between frames, without a restart.
        let graph = Graph {
            nodes: vec![AnyNode::Source(Source::new(SourceParams::Constant {
                value: 2.0,
            }))],
            connections: Vec::<Connection>::new(),
        };
        let mut driver = LiveDriver::new(
            Engine::new(validate(graph).expect("valid graph"), DT),
            ms(1000),
        );
        driver.advance(ms(20));

        let change = driver.set_params(0, &NodeSpec::Source(SourceParams::Constant { value: 7.0 }));
        driver.advance(ms(20));

        assert_eq!(change, ParamChange::Live);
        let values: Vec<Signal> = driver.history().iter().map(|s| s.signals[0]).collect();
        assert_eq!(
            values,
            vec![
                Signal::Scalar(2.0),
                Signal::Scalar(2.0),
                Signal::Scalar(7.0),
                Signal::Scalar(7.0)
            ]
        );
    }

    #[test]
    fn parameters_of_another_node_type_need_a_restart() {
        let mut driver = driver();

        assert_eq!(
            driver.set_params(0, &NodeSpec::Sum),
            ParamChange::NeedsRestart
        );
    }

    // ---- Divergence ----

    /// A Source whose output becomes infinite from step 2 on (a step to infinity at 0.02 s).
    fn diverging_engine() -> Engine {
        let graph = Graph {
            nodes: vec![AnyNode::Source(Source::new(SourceParams::Step {
                offset: 0.0,
                amplitude: f64::INFINITY,
                step_time: 0.02,
            }))],
            connections: Vec::<Connection>::new(),
        };
        Engine::new(validate(graph).expect("valid graph"), DT)
    }

    #[test]
    fn diverging_step_pauses_and_stays_out_of_the_history() {
        let mut driver = LiveDriver::new(diverging_engine(), WINDOW);

        driver.advance(ms(50));

        assert_eq!(step_indices(&driver), vec![0, 1]);
        assert!(driver.is_paused());
        assert!((driver.diverged_at().unwrap() - 0.02).abs() < 1e-12);
    }

    #[test]
    fn diverged_driver_cannot_resume() {
        let mut driver = LiveDriver::new(diverging_engine(), WINDOW);
        driver.advance(ms(50));

        driver.resume();

        assert!(driver.is_paused());
        assert_eq!(driver.advance(ms(50)), 0);
    }

    #[test]
    fn a_new_engine_clears_the_divergence() {
        let mut driver = LiveDriver::new(diverging_engine(), WINDOW);
        driver.advance(ms(50));

        driver.replace_engine(engine());

        assert_eq!(driver.diverged_at(), None);
        assert!(!driver.is_paused());
        assert_eq!(driver.advance(ms(20)), 2);
    }
}
