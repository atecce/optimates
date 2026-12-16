-- HUD's Fair Market Rents (huduser.gov): the 40th-percentile gross rent
-- (rent and utilities) HUD sets for each metro area and year, by number of
-- bedrooms; where HUD sets them by ZIP code (Small Area FMRs), one row
-- per ZIP, else zip ''. Public; one metro's rent beside the REITs',
-- Zillow's and Inside Airbnb's.

CREATE TABLE hud_fmr (
    year        integer NOT NULL,
    entity      text NOT NULL,          -- HUD's code: "METRO10180M10180"
    area_name   text NOT NULL,          -- "Abilene, TX MSA"
    zip         text NOT NULL,          -- '' for the metro as a whole
    efficiency  double precision,       -- dollars a month
    one_bedroom double precision,
    two_bedroom double precision,
    three_bedroom double precision,
    four_bedroom double precision,
    PRIMARY KEY (year, entity, zip)
);
