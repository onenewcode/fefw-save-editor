//! Pure support projection: points tiers, conversation phases, and exact flag targets.

/// One of the four support conversation stages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SupportRank {
    C,
    B,
    A,
    S,
}

impl SupportRank {
    /// All stages in ascending order.
    pub const ALL: [Self; 4] = [Self::C, Self::B, Self::A, Self::S];

    /// Parses a catalog rank label.
    #[must_use]
    pub fn from_label(label: &str) -> Option<Self> {
        match label {
            "C" => Some(Self::C),
            "B" => Some(Self::B),
            "A" => Some(Self::A),
            "S" => Some(Self::S),
            _ => None,
        }
    }

    /// Returns the game-facing stage marker.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::C => "C",
            Self::B => "B",
            Self::A => "A",
            Self::S => "S",
        }
    }
}

/// Points-derived level, deliberately separate from achieved conversations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PointTier {
    None,
    C,
    B,
    A,
    S,
}

impl PointTier {
    /// Maps confirmed points to the editor's display thresholds.
    #[must_use]
    pub const fn from_points(points: u32) -> Self {
        if points >= 3200 {
            Self::S
        } else if points >= 2400 {
            Self::A
        } else if points >= 1600 {
            Self::B
        } else if points >= 800 {
            Self::C
        } else {
            Self::None
        }
    }

    /// Returns the matching conversation rank, when the tier is not empty.
    #[must_use]
    pub const fn rank(self) -> Option<SupportRank> {
        match self {
            Self::None => None,
            Self::C => Some(SupportRank::C),
            Self::B => Some(SupportRank::B),
            Self::A => Some(SupportRank::A),
            Self::S => Some(SupportRank::S),
        }
    }
}

/// Whether a conversation stage exists in the catalog for a pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageSupport {
    Supported,
    NotSupported,
    Unknown,
}

/// Exact physical flag occurrence identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FlagOccurrenceKey {
    pub map_index: usize,
    pub entry_index: usize,
    pub occurrence: u32,
    pub hash: u32,
}

/// One observed flag occurrence used to resolve a conversation target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlagOccurrenceFact {
    pub key: FlagOccurrenceKey,
    pub value: i32,
    pub is_wide: bool,
}

/// The exact target resolved for a conversation action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConversationTarget {
    Unmapped,
    Missing,
    Exact(FlagOccurrenceKey),
    Ambiguous { count: usize },
}

/// Observed conversation state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhaseState {
    NotReached,
    Achieved,
    Unknown { value: i32 },
}

/// Whether a directional write may be offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteEligibility {
    Allowed,
    Unverified,
    CapabilityUnavailable,
    StaleCapability,
    Unsupported,
    MissingTarget,
    AmbiguousTarget,
    UnknownState,
    AlreadyAchieved,
    NotAchieved,
}

impl WriteEligibility {
    /// Returns whether the UI may expose an enabled action.
    #[must_use]
    pub const fn is_allowed(self) -> bool {
        matches!(self, Self::Allowed)
    }
}

/// A typed, revision-bound write capability supplied by an application port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectionCapability {
    Verified { revision: u64 },
    EvidenceRequired,
    Unavailable,
}

/// Capabilities observed for all directions of one conversation collection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConversationWriteCapabilities {
    pub observed_revision: u64,
    pub set_true: DirectionCapability,
    pub set_false: DirectionCapability,
}

impl ConversationWriteCapabilities {
    /// No typed application capability is available.
    pub const UNAVAILABLE: Self = Self {
        observed_revision: 0,
        set_true: DirectionCapability::Unavailable,
        set_false: DirectionCapability::Unavailable,
    };

    /// Both directions verified for one observed collection revision.
    #[must_use]
    pub const fn verified(observed_revision: u64) -> Self {
        Self {
            observed_revision,
            set_true: DirectionCapability::Verified {
                revision: observed_revision,
            },
            set_false: DirectionCapability::Verified {
                revision: observed_revision,
            },
        }
    }

    /// Only set-true verified for one observed collection revision.
    #[must_use]
    pub const fn set_true_only(observed_revision: u64) -> Self {
        Self {
            observed_revision,
            set_true: DirectionCapability::Verified {
                revision: observed_revision,
            },
            set_false: DirectionCapability::EvidenceRequired,
        }
    }
}

/// One C/B/A/S conversation stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConversationProjection {
    pub rank: SupportRank,
    pub support: StageSupport,
    pub state: PhaseState,
    pub target: ConversationTarget,
    pub set_true: WriteEligibility,
    pub set_false: WriteEligibility,
}

impl ConversationProjection {
    /// Returns whether this stage is both supported and achieved.
    #[must_use]
    pub const fn is_achieved(self) -> bool {
        matches!(self.support, StageSupport::Supported)
            && matches!(self.state, PhaseState::Achieved)
    }
}

/// Projects one stage from its catalog mapping and observed flag occurrence(s).
#[must_use]
pub fn project_conversation(
    rank: SupportRank,
    max_rank: Option<&str>,
    flag_hash: Option<u32>,
    facts: &[FlagOccurrenceFact],
    capabilities: ConversationWriteCapabilities,
) -> ConversationProjection {
    let support = match max_rank.map(SupportRank::from_label) {
        Some(Some(max)) if rank <= max => StageSupport::Supported,
        Some(Some(_)) => StageSupport::NotSupported,
        _ => StageSupport::Unknown,
    };
    let matching: Vec<_> = flag_hash.map_or_else(Vec::new, |hash| {
        facts
            .iter()
            .filter(|fact| fact.key.hash == hash)
            .copied()
            .collect()
    });
    let target = match flag_hash {
        None => ConversationTarget::Unmapped,
        Some(_) if matching.is_empty() => ConversationTarget::Missing,
        Some(_) if matching.len() == 1 => ConversationTarget::Exact(matching[0].key),
        Some(_) => ConversationTarget::Ambiguous {
            count: matching.len(),
        },
    };
    let state = phase_state(&matching);
    let set_true = true_eligibility(
        support,
        state,
        target,
        capabilities.set_true,
        capabilities.observed_revision,
    );
    let set_false = false_eligibility(
        support,
        state,
        target,
        capabilities.set_false,
        capabilities.observed_revision,
    );
    ConversationProjection {
        rank,
        support,
        state,
        target,
        set_true,
        set_false,
    }
}

fn phase_state(facts: &[FlagOccurrenceFact]) -> PhaseState {
    if facts.is_empty() {
        return PhaseState::NotReached;
    }
    if facts.iter().any(|fact| !(0..=1).contains(&fact.value)) {
        let value = facts
            .iter()
            .find(|fact| !(0..=1).contains(&fact.value))
            .map_or(0, |fact| fact.value);
        return PhaseState::Unknown { value };
    }
    if facts.iter().any(|fact| fact.value != 0) {
        PhaseState::Achieved
    } else {
        PhaseState::NotReached
    }
}

fn true_eligibility(
    support: StageSupport,
    state: PhaseState,
    target: ConversationTarget,
    capability: DirectionCapability,
    observed_revision: u64,
) -> WriteEligibility {
    match (support, state, target) {
        (StageSupport::NotSupported, _, _) | (StageSupport::Unknown, _, _) => {
            WriteEligibility::Unsupported
        }
        (_, PhaseState::Unknown { .. }, _) => WriteEligibility::UnknownState,
        (_, _, ConversationTarget::Unmapped | ConversationTarget::Missing) => {
            WriteEligibility::MissingTarget
        }
        (_, _, ConversationTarget::Ambiguous { .. }) => WriteEligibility::AmbiguousTarget,
        (_, PhaseState::Achieved, _) => WriteEligibility::AlreadyAchieved,
        (_, PhaseState::NotReached, ConversationTarget::Exact(_)) => {
            direction_eligibility(capability, observed_revision)
        }
    }
}

fn false_eligibility(
    support: StageSupport,
    state: PhaseState,
    target: ConversationTarget,
    capability: DirectionCapability,
    observed_revision: u64,
) -> WriteEligibility {
    match (support, state, target) {
        (StageSupport::NotSupported, _, _) | (StageSupport::Unknown, _, _) => {
            WriteEligibility::Unsupported
        }
        (_, PhaseState::Unknown { .. }, _) => WriteEligibility::UnknownState,
        (_, _, ConversationTarget::Unmapped | ConversationTarget::Missing) => {
            WriteEligibility::MissingTarget
        }
        (_, _, ConversationTarget::Ambiguous { .. }) => WriteEligibility::AmbiguousTarget,
        (_, PhaseState::NotReached, _) => WriteEligibility::NotAchieved,
        (_, PhaseState::Achieved, ConversationTarget::Exact(_)) => {
            direction_eligibility(capability, observed_revision)
        }
    }
}

fn direction_eligibility(
    capability: DirectionCapability,
    observed_revision: u64,
) -> WriteEligibility {
    match capability {
        DirectionCapability::Verified { revision } if revision == observed_revision => {
            WriteEligibility::Allowed
        }
        DirectionCapability::Verified { .. } => WriteEligibility::StaleCapability,
        DirectionCapability::EvidenceRequired => WriteEligibility::Unverified,
        DirectionCapability::Unavailable => WriteEligibility::CapabilityUnavailable,
    }
}

/// The highest supported, achieved stage; this is the relationship rank.
#[must_use]
pub fn relationship_rank(conversations: &[ConversationProjection; 4]) -> Option<SupportRank> {
    conversations
        .iter()
        .rev()
        .find(|conversation| conversation.is_achieved())
        .map(|conversation| conversation.rank)
}

/// Pair values relevant to the projection; `extra` is never mutated by this model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SupportPairProjection {
    pub points: u32,
    pub extra: u32,
    pub point_tier: PointTier,
    pub conversations: [ConversationProjection; 4],
}

impl SupportPairProjection {
    /// Builds a pair projection while keeping points and conversation state independent.
    #[must_use]
    pub fn new(points: u32, extra: u32, conversations: [ConversationProjection; 4]) -> Self {
        Self {
            points,
            extra,
            point_tier: PointTier::from_points(points),
            conversations,
        }
    }

    /// Returns the achieved relationship rank, not the points tier.
    #[must_use]
    pub fn relationship_rank(&self) -> Option<SupportRank> {
        relationship_rank(&self.conversations)
    }
}

/// Builds the file-scoped support draft key.
#[must_use]
pub fn draft_key(file_id: u64, pair_hash: u32) -> String {
    format!("support:{file_id}:{pair_hash:08X}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fact(map_index: usize, entry_index: usize, hash: u32, value: i32) -> FlagOccurrenceFact {
        FlagOccurrenceFact {
            key: FlagOccurrenceKey {
                map_index,
                entry_index,
                occurrence: 0,
                hash,
            },
            value,
            is_wide: false,
        }
    }

    #[test]
    fn point_tier_and_relationship_rank_are_independent() {
        let c = project_conversation(
            SupportRank::C,
            Some("S"),
            Some(1),
            &[fact(0, 0, 1, 1)],
            ConversationWriteCapabilities::UNAVAILABLE,
        );
        let b = project_conversation(
            SupportRank::B,
            Some("S"),
            Some(2),
            &[fact(0, 1, 2, 1)],
            ConversationWriteCapabilities::UNAVAILABLE,
        );
        let empty = |rank| {
            project_conversation(
                rank,
                Some("S"),
                None,
                &[],
                ConversationWriteCapabilities::UNAVAILABLE,
            )
        };
        let pair = SupportPairProjection::new(
            3200,
            0xCAFE_BABE,
            [c, b, empty(SupportRank::A), empty(SupportRank::S)],
        );
        assert_eq!(pair.point_tier, PointTier::S);
        assert_eq!(pair.relationship_rank(), Some(SupportRank::B));
        assert_eq!(pair.extra, 0xCAFE_BABE);
    }

    #[test]
    fn duplicate_conversation_hashes_are_ambiguous_and_not_writable() {
        let mut first = fact(0, 0, 0x1234, 0);
        first.key.occurrence = 0;
        let mut second = fact(1, 0, 0x1234, 0);
        second.key.occurrence = 0;
        let phase = project_conversation(
            SupportRank::C,
            Some("C"),
            Some(0x1234),
            &[first, second],
            ConversationWriteCapabilities::verified(0),
        );
        assert_eq!(phase.target, ConversationTarget::Ambiguous { count: 2 });
        assert_eq!(phase.set_true, WriteEligibility::AmbiguousTarget);
        assert_eq!(phase.set_false, WriteEligibility::AmbiguousTarget);
    }

    #[test]
    fn reverse_write_remains_disabled_when_only_set_true_is_verified() {
        let phase = project_conversation(
            SupportRank::C,
            Some("C"),
            Some(7),
            &[fact(0, 0, 7, 1)],
            ConversationWriteCapabilities::set_true_only(0),
        );
        assert_eq!(phase.state, PhaseState::Achieved);
        assert_eq!(phase.set_false, WriteEligibility::Unverified);
    }
}
