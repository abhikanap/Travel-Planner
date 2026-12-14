-- 0001_core.sql · Phase 1A core schema (W02b). See docs/contracts.md and specs/000-interfaces.md §5.
-- Objects are created unqualified so the migration runs in whatever schema is first on search_path
-- (integration tests use one schema per test).

-- ---------------------------------------------------------------- identity
CREATE TABLE owner (
    id          uuid PRIMARY KEY,
    issuer      text NOT NULL,
    subject     text NOT NULL,
    created_at  timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT owner_issuer_subject_uq UNIQUE (issuer, subject)
);

-- Local fixture mode uses an explicitly local owner.
INSERT INTO owner (id, issuer, subject)
VALUES ('00000000-0000-4000-8000-0000000000aa', 'local', 'local-demo')
ON CONFLICT (id) DO NOTHING;

-- ---------------------------------------------------------------- registry
CREATE TABLE registry_release (
    digest       text PRIMARY KEY,
    manifest_id  text NOT NULL,
    kind         text NOT NULL DEFAULT 'fixture',
    manifest     jsonb NOT NULL,
    created_at   timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT registry_release_kind_ck CHECK (kind IN ('fixture', 'schema', 'prompt', 'solver', 'model', 'provider')),
    CONSTRAINT registry_release_digest_ck CHECK (length(digest) > 0)
);
CREATE INDEX registry_release_created_idx ON registry_release (created_at DESC);

-- ---------------------------------------------------------------- trips
CREATE TABLE trip (
    id              uuid PRIMARY KEY,
    owner_id        uuid NOT NULL REFERENCES owner (id) ON DELETE CASCADE,
    brief           jsonb NOT NULL,
    schema_version  text NOT NULL,
    revision        bigint NOT NULL DEFAULT 1,
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT trip_revision_ck CHECK (revision >= 1),
    -- target for composite FKs that pin a child row to the same owner
    CONSTRAINT trip_id_owner_uq UNIQUE (id, owner_id)
);
CREATE INDEX trip_owner_updated_idx ON trip (owner_id, updated_at DESC);

-- ---------------------------------------------------------------- runs (lease columns used by W02c jobs)
CREATE TABLE run (
    id                uuid PRIMARY KEY,
    trip_id           uuid NOT NULL,
    owner_id          uuid NOT NULL,
    trip_revision     bigint NOT NULL,
    request_snapshot  jsonb NOT NULL,
    manifest_digest   text REFERENCES registry_release (digest),
    state             text NOT NULL DEFAULT 'queued',
    stage             text,
    attempt           integer NOT NULL DEFAULT 0,
    max_attempts      integer NOT NULL DEFAULT 3,
    lease_owner       text,
    lease_token       uuid,
    lease_expires_at  timestamptz,
    heartbeat_at      timestamptz,
    next_eligible_at  timestamptz NOT NULL DEFAULT now(),
    deadline_at       timestamptz,
    error_code        text,
    last_event_seq    bigint NOT NULL DEFAULT 0,
    result            jsonb,
    created_at        timestamptz NOT NULL DEFAULT now(),
    updated_at        timestamptz NOT NULL DEFAULT now(),
    finished_at       timestamptz,
    CONSTRAINT run_trip_owner_fk FOREIGN KEY (trip_id, owner_id) REFERENCES trip (id, owner_id) ON DELETE CASCADE,
    CONSTRAINT run_state_ck CHECK (state IN ('queued', 'running', 'completed', 'failed', 'canceled')),
    CONSTRAINT run_stage_ck CHECK (stage IS NULL OR stage IN
        ('brief', 'research', 'eligibility', 'scheduling', 'model_proposal', 'validation', 'publication')),
    CONSTRAINT run_attempt_ck CHECK (attempt >= 0 AND max_attempts >= 1),
    CONSTRAINT run_trip_revision_ck CHECK (trip_revision >= 1),
    CONSTRAINT run_last_event_seq_ck CHECK (last_event_seq >= 0),
    -- a lease is all-or-nothing and only exists while running
    CONSTRAINT run_lease_ck CHECK (
        (lease_token IS NULL AND lease_owner IS NULL AND lease_expires_at IS NULL)
        OR (state = 'running' AND lease_token IS NOT NULL AND lease_owner IS NOT NULL AND lease_expires_at IS NOT NULL)),
    CONSTRAINT run_result_ck CHECK (result IS NULL OR state = 'completed'),
    -- target for selection's composite FK (run belongs to the selection's trip)
    CONSTRAINT run_id_trip_uq UNIQUE (id, trip_id)
);
-- claimable work: queued by eligibility time; running by lease expiry (sweeper)
CREATE INDEX run_claimable_idx ON run (next_eligible_at) WHERE state = 'queued';
CREATE INDEX run_lease_expiry_idx ON run (lease_expires_at) WHERE state = 'running';
CREATE INDEX run_trip_created_idx ON run (trip_id, created_at DESC);
CREATE INDEX run_owner_idx ON run (owner_id);

CREATE TABLE run_event (
    run_id        uuid NOT NULL REFERENCES run (id) ON DELETE CASCADE,
    seq           bigint NOT NULL,
    version       integer NOT NULL DEFAULT 1,
    kind          text NOT NULL,
    stage         text,
    attempt       integer NOT NULL DEFAULT 0,
    at            timestamptz NOT NULL DEFAULT now(),
    parent_span   text,
    duration_ms   bigint,
    outcome       text,
    counts        jsonb,
    reason_code   text,
    evidence_ids  text[] NOT NULL DEFAULT '{}',
    PRIMARY KEY (run_id, seq),
    CONSTRAINT run_event_seq_ck CHECK (seq >= 1),
    CONSTRAINT run_event_kind_ck CHECK (kind IN
        ('run_queued', 'stage_started', 'stage_finished', 'tool_finished', 'run_completed', 'run_failed', 'run_canceled')),
    CONSTRAINT run_event_stage_ck CHECK (stage IS NULL OR stage IN
        ('brief', 'research', 'eligibility', 'scheduling', 'model_proposal', 'validation', 'publication')),
    CONSTRAINT run_event_duration_ck CHECK (duration_ms IS NULL OR duration_ms >= 0),
    CONSTRAINT run_event_counts_ck CHECK (counts IS NULL OR jsonb_typeof(counts) = 'object')
);

-- ---------------------------------------------------------------- catalog (seeded from fixtures; `raw` keeps the full record)
CREATE TABLE source_version (
    id              text PRIMARY KEY,
    uri             text NOT NULL,
    publisher       text NOT NULL,
    captured_at     timestamptz,
    effective_from  timestamptz,
    effective_to    timestamptz,
    rights          text NOT NULL,
    content_sha256  text,
    locator         text,
    raw             jsonb NOT NULL,
    CONSTRAINT source_version_effective_ck CHECK (effective_to IS NULL OR effective_from IS NULL OR effective_to >= effective_from)
);

CREATE TABLE place (
    id            text PRIMARY KEY,
    name          text NOT NULL,
    borough       text,
    kind          text NOT NULL DEFAULT 'poi',
    -- NULL for non-visit places (airports, lodging, terminals)
    category      text,
    setting       text,
    timezone      text NOT NULL DEFAULT 'America/New_York',
    duration_min  integer,
    reservation   text,
    step_free     boolean,
    lat           double precision,
    lon           double precision,
    source_id     text NOT NULL REFERENCES source_version (id),
    raw           jsonb NOT NULL,
    CONSTRAINT place_kind_ck CHECK (kind IN ('poi', 'airport', 'lodging', 'terminal')),
    CONSTRAINT place_category_ck CHECK (category IS NULL OR category IN ('museum', 'restaurant', 'show', 'outdoor', 'theme_park', 'occasion')),
    CONSTRAINT place_setting_ck CHECK (setting IS NULL OR setting IN ('indoor', 'outdoor', 'mixed')),
    CONSTRAINT place_reservation_ck CHECK (reservation IS NULL OR reservation IN ('required', 'not_required', 'unknown')),
    CONSTRAINT place_duration_ck CHECK (duration_min IS NULL OR duration_min >= 0)
);
CREATE INDEX place_borough_idx ON place (borough);

CREATE TABLE route_leg (
    id          text PRIMARY KEY,
    from_place  text NOT NULL REFERENCES place (id),
    to_place    text NOT NULL REFERENCES place (id),
    mode        text NOT NULL,
    minutes     integer NOT NULL,
    step_free   boolean,
    available   boolean NOT NULL DEFAULT true,
    source_id   text NOT NULL REFERENCES source_version (id),
    raw         jsonb NOT NULL,
    CONSTRAINT route_leg_mode_ck CHECK (mode IN ('subway', 'walk', 'car', 'ferry', 'bus', 'air')),
    CONSTRAINT route_leg_minutes_ck CHECK (minutes >= 0)
);
CREATE INDEX route_leg_endpoints_idx ON route_leg (from_place, to_place);

CREATE TABLE offer (
    id                 text NOT NULL,
    version            integer NOT NULL,
    provider           text NOT NULL,
    kind               text NOT NULL,
    title              text NOT NULL,
    party_total_minor  bigint NOT NULL,
    currency           text NOT NULL,
    price_label        text NOT NULL,
    checked_at         timestamptz NOT NULL,
    expires_at         timestamptz,
    local_zone         text NOT NULL,
    supplier_url       text,
    included_in_cash   boolean NOT NULL DEFAULT true,
    parent_offer_id    text,
    terms_version_id   text,
    source_id          text NOT NULL REFERENCES source_version (id),
    raw                jsonb NOT NULL,
    PRIMARY KEY (id, version),
    CONSTRAINT offer_version_ck CHECK (version >= 1),
    CONSTRAINT offer_kind_ck CHECK (kind IN ('transport', 'lodging', 'meals', 'admissions', 'transfers', 'mandatory_fee', 'hold')),
    CONSTRAINT offer_price_label_ck CHECK (price_label IN ('quote', 'estimate', 'refundable_hold')),
    CONSTRAINT offer_currency_ck CHECK (currency ~ '^[A-Z]{3}$'),
    -- a refundable hold never counts toward the cash total
    CONSTRAINT offer_hold_cash_ck CHECK (price_label <> 'refundable_hold' OR included_in_cash = false)
);
CREATE INDEX offer_kind_idx ON offer (kind);

CREATE TABLE clause (
    id                    text PRIMARY KEY,
    offer_id              text NOT NULL,
    offer_version         integer NOT NULL,
    source_version_id     text NOT NULL REFERENCES source_version (id),
    section               text NOT NULL,
    text                  text NOT NULL,
    kind                  text NOT NULL,
    cutoff_local          text,
    cutoff_zone           text,
    penalty_before_minor  bigint,
    penalty_after_minor   bigint,
    currency              text,
    conflict_group        text,
    raw                   jsonb NOT NULL,
    CONSTRAINT clause_offer_fk FOREIGN KEY (offer_id, offer_version) REFERENCES offer (id, version),
    CONSTRAINT clause_kind_ck CHECK (kind IN ('cancellation')),
    CONSTRAINT clause_cutoff_ck CHECK ((cutoff_local IS NULL) = (cutoff_zone IS NULL))
);
CREATE INDEX clause_offer_idx ON clause (offer_id, offer_version);

-- ---------------------------------------------------------------- results
CREATE TABLE variant (
    id                 uuid PRIMARY KEY,
    run_id             uuid NOT NULL REFERENCES run (id) ON DELETE CASCADE,
    label              text NOT NULL,
    rank               integer NOT NULL,
    cash_total_minor   bigint NOT NULL,
    holds_total_minor  bigint NOT NULL DEFAULT 0,
    currency           text NOT NULL,
    payload            jsonb NOT NULL,
    created_at         timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT variant_label_ck CHECK (label IN ('value', 'balanced', 'flexible_comfort', 'interest_led')),
    CONSTRAINT variant_rank_ck CHECK (rank BETWEEN 1 AND 4),
    CONSTRAINT variant_currency_ck CHECK (currency ~ '^[A-Z]{3}$'),
    CONSTRAINT variant_run_rank_uq UNIQUE (run_id, rank),
    CONSTRAINT variant_run_label_uq UNIQUE (run_id, label),
    CONSTRAINT variant_id_run_uq UNIQUE (id, run_id)
);

-- One selection per trip. Composite FKs enforce: the variant belongs to the run, and the run belongs to the trip.
CREATE TABLE selection (
    trip_id     uuid PRIMARY KEY REFERENCES trip (id) ON DELETE CASCADE,
    run_id      uuid NOT NULL,
    variant_id  uuid NOT NULL,
    revision    bigint NOT NULL DEFAULT 1,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT selection_run_trip_fk FOREIGN KEY (run_id, trip_id) REFERENCES run (id, trip_id) ON DELETE CASCADE,
    CONSTRAINT selection_variant_run_fk FOREIGN KEY (variant_id, run_id) REFERENCES variant (id, run_id) ON DELETE CASCADE,
    CONSTRAINT selection_revision_ck CHECK (revision >= 1)
);

CREATE TABLE run_evidence (
    run_id         uuid NOT NULL REFERENCES run (id) ON DELETE CASCADE,
    evidence_kind  text NOT NULL,
    evidence_id    text NOT NULL,
    evidence_version integer NOT NULL DEFAULT 0,
    created_at     timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (run_id, evidence_kind, evidence_id, evidence_version),
    CONSTRAINT run_evidence_kind_ck CHECK (evidence_kind IN
        ('source_version', 'offer', 'clause', 'place', 'route_leg', 'registry_release'))
);

-- ---------------------------------------------------------------- idempotency
CREATE TABLE idempotency_record (
    owner_id      uuid NOT NULL REFERENCES owner (id) ON DELETE CASCADE,
    operation     text NOT NULL,
    client_key    text NOT NULL,
    request_hash  text NOT NULL,
    resource_id   uuid NOT NULL,
    -- scope used to purge records with their trip (DELETE /trips/{id})
    trip_id       uuid REFERENCES trip (id) ON DELETE CASCADE,
    response      jsonb NOT NULL,
    created_at    timestamptz NOT NULL DEFAULT now(),
    expires_at    timestamptz NOT NULL DEFAULT now() + interval '24 hours',
    PRIMARY KEY (owner_id, operation, client_key),
    CONSTRAINT idempotency_operation_ck CHECK (operation IN ('create_run', 'create_trip')),
    CONSTRAINT idempotency_key_ck CHECK (length(client_key) BETWEEN 1 AND 255)
);
CREATE INDEX idempotency_expires_idx ON idempotency_record (expires_at);
