-- Keep gateway cost below the currency's minor-unit precision without truncation.
-- Values remain expressed in minor units (for example, USD cents) with nine
-- fractional digits. Budget decisions round accumulated spend up conservatively.
ALTER TABLE usage_events
    ALTER COLUMN cost_minor TYPE NUMERIC(30, 9)
    USING cost_minor::NUMERIC(30, 9);

ALTER TABLE usage_events
    ALTER COLUMN cost_minor SET DEFAULT 0;
