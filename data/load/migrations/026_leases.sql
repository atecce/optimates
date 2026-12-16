-- Asking rents by lease term (lib's equities::leases, data/leases): the
-- properties, where they are, and each snapshot's quotes, one row per
-- unit, move-in day, term and furnishing. The premium of short leases
-- over a year's is read from these.

CREATE TABLE lease_property (
    source    text NOT NULL,           -- "eqr"
    url       text NOT NULL,           -- the property's page
    name      text NOT NULL,
    address   text NOT NULL,
    city      text NOT NULL,
    state     text NOT NULL,
    zip       text NOT NULL,
    latitude  double precision NOT NULL,
    longitude double precision NOT NULL,
    PRIMARY KEY (source, url)
);
CREATE INDEX lease_property_state_idx ON lease_property (state, city);

CREATE TABLE lease_quote (
    source    text NOT NULL,
    url       text NOT NULL,
    snapshot  date NOT NULL,           -- the day the page was read
    unit      text NOT NULL,
    bedrooms  integer NOT NULL,
    sqft      double precision NOT NULL,
    available date NOT NULL,           -- the move-in day quoted
    months    integer NOT NULL,
    price     double precision NOT NULL,  -- monthly, dollars
    furnished boolean NOT NULL,
    PRIMARY KEY (source, url, snapshot, unit, available, months, furnished),
    FOREIGN KEY (source, url) REFERENCES lease_property
);
CREATE INDEX lease_quote_snapshot_idx ON lease_quote (snapshot, months);

-- Where each Inside Airbnb listing is (its listings.csv's coordinates,
-- which Inside Airbnb blurs by up to 150 meters), for the map.
CREATE TABLE airbnb_location (
    snapshot  date NOT NULL,
    state     text NOT NULL,
    city      text NOT NULL,
    id        bigint NOT NULL,
    name      text NOT NULL,
    latitude  double precision NOT NULL,
    longitude double precision NOT NULL,
    PRIMARY KEY (snapshot, state, city, id)
);
