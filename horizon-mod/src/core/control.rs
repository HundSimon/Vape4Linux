//! Who may steer the view, hold back the attack key or lock the clickers (`ModuleControlClaim`,
//! `SharedModuleControlClaims`, spec `core.md` section 5). Owners are module names. Disabling a
//! module releases everything it holds (`Claims::release_all`, called by the registry).

pub type Owner = &'static str;

/// A priority-aware claim. A higher-priority module that asks while another owns it becomes the
/// pending owner and takes over the next time it asks, once the owner released.
#[derive(Default)]
pub struct Claim {
    owner: Option<Owner>,
    pending: Option<Owner>,
    priorities: Vec<(Owner, i32)>,
}

impl Claim {
    pub fn set_priority(&mut self, m: Owner, priority: i32) {
        self.priorities.retain(|(o, _)| *o != m);
        self.priorities.push((m, priority));
    }

    pub fn priority(&self, m: Owner) -> i32 {
        self.priorities.iter().find(|(o, _)| *o == m).map_or(0, |(_, p)| *p)
    }

    pub fn owner(&self) -> Option<Owner> {
        self.owner
    }

    pub fn is_claimed(&self) -> bool {
        self.owner.is_some()
    }

    /// Takes the claim when it is free and no one else is pending.
    pub fn try_claim(&mut self, m: Owner) -> bool {
        if self.owner.is_some() || self.pending.is_some_and(|p| p != m) {
            return false;
        }
        self.pending = None;
        self.owner = Some(m);
        true
    }

    /// `try_claim`, or queue `m` as pending when it outranks the owner. Returns true only when `m`
    /// now owns the claim.
    pub fn try_acquire(&mut self, m: Owner) -> bool {
        if self.try_claim(m) {
            return true;
        }
        if let Some(owner) = self.owner {
            if owner != m
                && !self.pending.is_some_and(|p| p != m)
                && self.priority(m) > self.priority(owner)
            {
                self.pending = Some(m);
            }
        }
        false
    }

    /// The usual call: true when `m` owns the claim after this.
    pub fn acquire(&mut self, m: Owner) -> bool {
        self.is_owned_by(m) || self.try_acquire(m)
    }

    pub fn release(&mut self, m: Owner) -> bool {
        if self.pending == Some(m) {
            self.pending = None;
            return true;
        }
        if self.owner != Some(m) {
            return false;
        }
        self.owner = None;
        true
    }

    /// Owned by `m` with no one waiting to take over.
    pub fn is_owned_by(&self, m: Owner) -> bool {
        self.owner == Some(m) && self.pending.is_none()
    }

    /// Someone else holds or is about to take the claim; `m` should pause.
    pub fn is_blocked_for(&self, m: Owner) -> bool {
        let p = |o: Owner| self.priority(o);
        let held_by_other = self.owner.is_some_and(|o| o != m && p(m) <= p(o));
        let pending_other =
            self.pending.is_some_and(|q| q != m && self.owner.is_some_and(|o| p(q) > p(o)));
        held_by_other || pending_other
    }
}

/// A plain flag claim (`lock`/`unlock`/`is_locked`), remembering who set it.
#[derive(Default)]
pub struct Lock {
    holders: Vec<Owner>,
}

impl Lock {
    pub fn lock(&mut self, m: Owner) {
        if !self.holders.contains(&m) {
            self.holders.push(m);
        }
    }
    pub fn unlock(&mut self, m: Owner) {
        self.holders.retain(|h| *h != m);
    }
    pub fn is_locked(&self) -> bool {
        !self.holders.is_empty()
    }
    /// Locked by a module other than `m`.
    pub fn is_locked_for(&self, m: Owner) -> bool {
        self.holders.iter().any(|h| *h != m)
    }
}

/// Forces the forward key on or off for a tick (`forward_movement_override`: HitFlick, WTap).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Forward {
    Press,
    Release,
}

/// The shared claims. See the table in `specs/core.md` section 5 for who uses which.
#[derive(Default)]
pub struct Claims {
    /// Who may steer the view.
    pub rotation: Claim,
    /// The attack key is held back (lag, blink, hit delays).
    pub primary_action: Claim,
    /// The use key is held back.
    pub secondary_action: Claim,
    /// Something owns the use key (scaffolds, AutoMace, pearl catching); FastPlace and RightClicker back off.
    pub right_click_use: Lock,
    /// The clickers must not click (Clutch, AutoLadder, BowAimbot).
    pub mouse_buttons: Lock,
    /// Player movement keys are driven by a module.
    pub movement_input: Lock,
    /// A nested world render is running; FreeLook and Freecam do not re-enter.
    pub render_pass: Lock,
    /// Leave the vanilla crosshair target alone.
    pub mouse_over_update: Lock,
    /// An inventory module is clicking (`isOtherInventoryActionActive`): the others wait.
    pub inventory: Lock,
    pub forward: Option<(Owner, Forward)>,
    /// Signals one module publishes for another, refreshed each tick by the publisher.
    /// HitSelect's pause mode is holding hits back (read by the left clicker).
    pub hit_select_pause: bool,
    /// BlockHit wants `key.use` pressed with each left click.
    pub block_hit: bool,
    /// LeftClicker is on: it does the clicking, so BlockHit's manual mode stands back.
    pub left_clicker_on: bool,
}

impl Claims {
    pub fn release_all(&mut self, m: Owner) {
        for claim in [&mut self.rotation, &mut self.primary_action, &mut self.secondary_action] {
            claim.release(m);
            claim.release(m);
        }
        for lock in [
            &mut self.right_click_use,
            &mut self.mouse_buttons,
            &mut self.movement_input,
            &mut self.render_pass,
            &mut self.mouse_over_update,
        ] {
            lock.unlock(m);
        }
        if self.forward.is_some_and(|(o, _)| o == m) {
            self.forward = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn higher_priority_waits_then_takes_over() {
        let mut c = Claim::default();
        c.set_priority("Freecam", 100);
        assert!(c.acquire("Scaffold"));
        assert!(!c.acquire("Freecam"));
        assert!(!c.is_owned_by("Scaffold"), "a pending owner means the owner should yield");
        assert!(c.is_blocked_for("Scaffold"));
        assert!(c.release("Scaffold"));
        assert!(c.acquire("Freecam"));
        assert!(c.is_blocked_for("Scaffold"));
        assert!(!c.acquire("Scaffold"), "lower priority never queues");
    }

    #[test]
    fn release_all_frees_locks_and_claims() {
        let mut c = Claims::default();
        c.rotation.acquire("Clutch");
        c.mouse_buttons.lock("Clutch");
        c.release_all("Clutch");
        assert!(!c.rotation.is_claimed() && !c.mouse_buttons.is_locked());
    }
}
