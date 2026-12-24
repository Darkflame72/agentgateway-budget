ALTER TABLE users ADD COLUMN allocated_minor BIGINT CHECK (allocated_minor >= 0);
