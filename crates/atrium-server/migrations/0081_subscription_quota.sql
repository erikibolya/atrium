-- One eligible prompt session per run: planning runs never enter independent review.
ALTER TABLE runs ADD COLUMN dispatched_reviewer_model text;
CREATE TABLE subscription_quota (
    run_id uuid NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
    after_phase boolean NOT NULL,
    orchestration boolean NOT NULL,
    model text,
    boundary jsonb NOT NULL CHECK (jsonb_typeof(boundary) = 'object'),
    PRIMARY KEY (run_id, after_phase)
);
-- Automatic evidence is immutable even after manual supplementation or redelivery.
CREATE TABLE subscription_quota_manual (
    run_id uuid NOT NULL,
    after_phase boolean NOT NULL,
    window_key text NOT NULL CHECK (window_key IN ('rolling','weekly','monthly')),
    reading jsonb NOT NULL CHECK (jsonb_typeof(reading) = 'object'),
    recorded_by uuid REFERENCES accounts(id) ON DELETE SET NULL,
    recorded_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (run_id, after_phase, window_key),
    FOREIGN KEY (run_id, after_phase) REFERENCES subscription_quota ON DELETE CASCADE
);
