//! Variables the settings keep in the guest's environment, unless the guest
//! has set them itself.

use crate::cpu::Cpu;
use crate::savestate::{Reader, Result, State, Writer};

/// A variable a setting wants: its name, and its value, or None for none.
pub type Rule = (&'static str, Option<String>);

/// The guest's environment, as the injector changes it.
pub trait GuestEnvironment {
    fn get(&self, name: &str) -> Option<&str>;
    /// Set a variable, or remove it for an empty value; false when it doesn't fit.
    fn set(&mut self, name: &str, value: &str) -> bool;
}

impl GuestEnvironment for Cpu {
    fn get(&self, name: &str) -> Option<&str> {
        self.get_env(name)
    }

    fn set(&mut self, name: &str, value: &str) -> bool {
        self.set_env(name, value)
    }
}

/// Brings the rules' variables into the environment. A variable the guest
/// sets, changes or removes is the guest's from then on.
#[derive(Debug, Default)]
pub struct EnvInjector {
    rules: Vec<Rule>,
    /// The variables injected, with the values they were given.
    injected: Vec<(String, String)>,
    /// The variables the guest has taken over; the injector leaves them alone.
    guest: Vec<String>,
}

impl EnvInjector {
    pub fn set_rules(&mut self, rules: Vec<Rule>) {
        self.rules = rules;
    }

    /// Forget what was put in and taken over.
    pub fn forget(&mut self) {
        self.injected.clear();
        self.guest.clear();
    }

    /// Bring the environment in line with the rules; false if a variable didn't fit.
    pub fn apply<E: GuestEnvironment + ?Sized>(&mut self, env: &mut E) -> bool {
        for (name, value) in std::mem::take(&mut self.injected) {
            if env.get(&name) == Some(value.as_str()) {
                self.injected.push((name, value));
            } else {
                self.take_over(name);
            }
        }
        let stale: Vec<String> = self
            .injected
            .iter()
            .filter(|(name, _)| !self.rules.iter().any(|(rule, _)| rule.eq_ignore_ascii_case(name)))
            .map(|(name, _)| name.clone())
            .collect();
        let mut fit = true;
        for name in stale {
            fit &= self.clear(env, &name);
        }
        for (name, wanted) in self.rules.clone() {
            fit &= match wanted {
                Some(value) => self.inject(env, name, &value),
                None => self.clear(env, name),
            };
        }
        fit
    }

    fn is_guest(&self, name: &str) -> bool {
        self.guest.iter().any(|g| g.eq_ignore_ascii_case(name))
    }

    fn take_over(&mut self, name: String) {
        if !self.is_guest(&name) {
            self.guest.push(name);
        }
    }

    fn inject<E: GuestEnvironment + ?Sized>(&mut self, env: &mut E, name: &str, value: &str) -> bool {
        match self.injected.iter().position(|(n, _)| n.eq_ignore_ascii_case(name)) {
            Some(i) => {
                if self.injected[i].1 == value {
                    return true;
                }
                if !env.set(name, value) {
                    return false;
                }
                self.injected[i].1 = value.to_string();
                true
            }
            None if self.is_guest(name) || env.get(name).is_some() => true,
            None => {
                if !env.set(name, value) {
                    return false;
                }
                self.injected.push((name.to_ascii_uppercase(), value.to_string()));
                true
            }
        }
    }

    fn clear<E: GuestEnvironment + ?Sized>(&mut self, env: &mut E, name: &str) -> bool {
        match self.injected.iter().position(|(n, _)| n.eq_ignore_ascii_case(name)) {
            Some(i) => {
                self.injected.remove(i);
                env.set(name, "")
            }
            None => true,
        }
    }
}

/// The record only: the rules come from the settings, not the state.
impl State for EnvInjector {
    fn save(&self, w: &mut Writer) {
        self.injected.save(w);
        self.guest.save(w);
    }

    fn load(&mut self, r: &mut Reader) -> Result<()> {
        self.injected.load(r)?;
        self.guest.load(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::voodoo::VoodooSettings;

    fn gamma(value: Option<f32>) -> Vec<Rule> {
        VoodooSettings {
            enabled: true,
            gamma: value,
            ..Default::default()
        }
        .environment()
    }

    fn cpu() -> Box<Cpu> {
        Cpu::new(std::path::PathBuf::from("."))
    }

    #[test]
    fn loading_keeps_guest_changes_and_removals_under_new_rules() {
        let mut original = cpu();
        original.set_env_rules(gamma(Some(1.5)));
        assert!(original.set_env("SST_GGAMMA", "2"));
        assert!(original.set_env("SST_BGAMMA", ""));
        original.apply_env_rules();
        let mut w = Writer::new();
        original.env_injector.save(&mut w);

        let mut restored = EnvInjector::default();
        restored.set_rules(gamma(None));
        restored.load(&mut Reader::new(&w.buf)).unwrap();
        assert_eq!(original.get_env("SST_RGAMMA"), Some("1.5"));
        assert!(restored.apply(&mut *original));
        assert_eq!(original.get_env("SST_GGAMMA"), Some("2"));
        assert_eq!(original.get_env("SST_RGAMMA"), None);

        // Only the saved ownership record distinguishes a deletion
        // from a variable that has never been injected.
        restored.set_rules(gamma(Some(3.0)));
        assert!(restored.apply(&mut *original));
        assert_eq!(original.get_env("SST_BGAMMA"), None);
        assert_eq!(original.get_env("SST_RGAMMA"), Some("3"));
    }

    #[test]
    fn reapplying_gamma_leaves_one_copy_of_each_variable_in_the_dos_block() {
        let mut cpu = cpu();
        let mut injector = EnvInjector::default();
        injector.set_rules(gamma(Some(1.5)));
        assert!(injector.apply(&mut *cpu));
        let block = cpu.environment_block("");
        let mut vars: Vec<_> = block
            .split(|&b| b == 0)
            .filter(|field| field.starts_with(b"SST_"))
            .collect();
        vars.sort_unstable();
        assert_eq!(
            vars,
            [b"SST_BGAMMA=1.5", b"SST_GGAMMA=1.5", b"SST_RGAMMA=1.5"]
        );
        assert!(injector.apply(&mut *cpu));
        assert_eq!(cpu.environment_block(""), block);
    }

    #[test]
    fn disabling_gamma_preserves_a_preexisting_guest_value() {
        let mut cpu = cpu();
        assert!(cpu.set_env("sst_ggamma", "2"));
        assert!(cpu.set_env("SST_BGAMMA", "9"));
        cpu.set_env_rules(gamma(Some(1.5)));
        assert_eq!(cpu.get_env("SST_GGAMMA"), Some("2"));
        assert_eq!(cpu.get_env("SST_RGAMMA"), Some("1.5"));
        cpu.set_env_rules(gamma(None));
        assert_eq!(cpu.get_env("SST_RGAMMA"), None);
        assert_eq!(cpu.get_env("SST_BGAMMA"), Some("9"));
    }

    #[test]
    fn reapplying_respects_guest_edits_and_deletions() {
        let mut cpu = cpu();
        cpu.set_env_rules(gamma(Some(1.5)));
        assert_eq!(cpu.get_env("SST_BGAMMA"), Some("1.5"));
        assert!(cpu.set_env("sst_rgamma", "2"));
        assert!(cpu.set_env("SST_BGAMMA", ""));
        cpu.apply_env_rules();
        assert_eq!(cpu.get_env("SST_RGAMMA"), Some("2"));
        assert_eq!(cpu.get_env("SST_BGAMMA"), None);
        cpu.set_env_rules(gamma(Some(3.0)));
        assert_eq!(cpu.get_env("SST_RGAMMA"), Some("2"));
        assert_eq!(cpu.get_env("SST_GGAMMA"), Some("3"));
        assert_eq!(cpu.get_env("SST_BGAMMA"), None);
    }

    #[test]
    fn a_changed_setting_updates_only_variables_the_guest_left_alone() {
        let mut cpu = cpu();
        cpu.set_env_rules(gamma(Some(1.5)));
        assert!(cpu.set_env("SST_RGAMMA", "2"));
        cpu.set_env_rules(gamma(Some(3.0)));
        assert_eq!(cpu.get_env("SST_RGAMMA"), Some("2"));
        assert_eq!(cpu.get_env("SST_GGAMMA"), Some("3"));
        cpu.set_env_rules(gamma(Some(2.0)));
        assert_eq!(cpu.get_env("SST_BGAMMA"), Some("2"));
    }

    #[test]
    fn dropping_rules_removes_their_variables() {
        let mut cpu = cpu();
        cpu.set_env_rules(gamma(Some(1.5)));
        assert_eq!(cpu.get_env("SST_GGAMMA"), Some("1.5"));
        cpu.set_env_rules(Vec::new());
        assert_eq!(cpu.get_env("SST_GGAMMA"), None);
    }

    #[test]
    fn failed_injection_leaves_the_environment_intact_and_can_be_retried() {
        let mut cpu = cpu();
        // Fill DOS's environment until even a short variable won't fit.
        let capacity = crate::dos_data::layout(&cpu.bus).environment_bytes();
        let mut size = 0;
        let mut step = capacity.next_power_of_two();
        while step > 0 {
            if cpu.set_env("FILL", &"x".repeat(size + step)) {
                size += step;
            }
            step /= 2;
        }
        let block = cpu.environment_block("");
        let mut injector = EnvInjector::default();
        injector.set_rules(gamma(Some(1.5)));
        assert!(!injector.apply(&mut *cpu));
        assert_eq!(cpu.environment_block(""), block);
        assert!(cpu.set_env("FILL", ""));
        assert!(injector.apply(&mut *cpu));
        assert_eq!(cpu.get_env("SST_RGAMMA"), Some("1.5"));
        assert_eq!(cpu.get_env("SST_GGAMMA"), Some("1.5"));
        assert_eq!(cpu.get_env("SST_BGAMMA"), Some("1.5"));
    }
}
