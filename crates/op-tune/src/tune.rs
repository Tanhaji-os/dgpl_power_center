use crate::input::{InputImmunityResult, InputOptimizer};
use crate::scheduler::{ProcessTuneResult, SchedulerOptimizer};
use crate::sysctl::{SysctlOptimizer, SysctlResult};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TuneReport {
    pub sysctl_results: Vec<SysctlResult>,
    pub input_immunity: InputImmunityResult,
    pub scheduler_tuning: ProcessTuneResult,
    pub success: bool,
}

pub struct SystemTuner;

impl SystemTuner {
    pub fn tune_all() -> TuneReport {
        let sysctl_results = SysctlOptimizer::apply_all();
        let input_immunity = InputOptimizer::apply_immunity();
        let scheduler_tuning = SchedulerOptimizer::apply_priorities();

        let all_sysctl_ok = sysctl_results.iter().all(|r| r.applied);
        let success = all_sysctl_ok && input_immunity.errors == 0;

        TuneReport {
            sysctl_results,
            input_immunity,
            scheduler_tuning,
            success,
        }
    }
}

