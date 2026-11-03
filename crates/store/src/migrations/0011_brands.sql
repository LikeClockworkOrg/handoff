-- Brands (docs/plan-branding.md): saved presets of colours, fonts, logo and words for exports.
-- The settings are the export crate's Brand as JSON; a brand's logo and imported fonts are
-- copied into brands/<id>/ in the data folder. The setting `brand` names the default preset;
-- none means Handoff's own look.
CREATE TABLE brand (
    id          INTEGER PRIMARY KEY,
    name        TEXT NOT NULL,
    settings    TEXT NOT NULL DEFAULT '{}',
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
);
