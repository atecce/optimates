-- Inside Airbnb's listings (insideairbnb.com, CC BY 4.0), one row per
-- listing per snapshot, as scraped: what each city's short-term rental
-- supply asks of guests. The share requiring 30 nights or more is the
-- measure of short lets turning into leases.

CREATE TABLE airbnb_listing (
    snapshot        date NOT NULL,
    state           text NOT NULL,
    city            text NOT NULL,
    id              bigint NOT NULL,
    room_type       text NOT NULL,
    price           double precision,      -- dollars a night, as listed
    minimum_nights  integer,
    maximum_nights  integer,
    availability_365 integer,
    reviews_ltm     integer,               -- reviews in the last twelve months
    occupancy_l365d integer,               -- Inside Airbnb's estimate of nights booked
    licensed        boolean NOT NULL,
    PRIMARY KEY (snapshot, state, city, id)
);
