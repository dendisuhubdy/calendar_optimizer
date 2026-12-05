//! The 196 countries (193 UN members, Vatican City, Palestine, Taiwan), each
//! with one city worth a 10-14 day trip and its approximate coordinates.

pub struct Country {
    pub name: &'static str,
    pub city: &'static str,
    pub lat: f64,
    pub lon: f64,
}

const fn c(name: &'static str, city: &'static str, lat: f64, lon: f64) -> Country {
    Country { name, city, lat, lon }
}

pub fn find(name: &str) -> Option<&'static Country> {
    COUNTRIES.iter().find(|c| c.name.eq_ignore_ascii_case(name.trim()))
}

/// Rough door-to-door flight time between two points, in hours.
pub fn flight_hours(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let (p1, p2) = (lat1.to_radians(), lat2.to_radians());
    let (dp, dl) = (p2 - p1, (lon2 - lon1).to_radians());
    let a = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    let km = 2.0 * 6371.0 * a.sqrt().asin();
    km / 850.0 + 1.0
}

/// The same trip on a private jet: a little faster and far less waiting.
pub fn jet_hours(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let commercial_km = (flight_hours(lat1, lon1, lat2, lon2) - 1.0) * 850.0;
    commercial_km / 900.0 + 0.5
}

pub const COUNTRIES: &[Country] = &[
    // Africa
    c("Algeria", "Algiers", 36.8, 3.1),
    c("Angola", "Luanda", -8.8, 13.2),
    c("Benin", "Cotonou", 6.4, 2.4),
    c("Botswana", "Gaborone", -24.7, 25.9),
    c("Burkina Faso", "Ouagadougou", 12.4, -1.5),
    c("Burundi", "Bujumbura", -3.4, 29.4),
    c("Cabo Verde", "Praia", 14.9, -23.5),
    c("Cameroon", "Douala", 4.05, 9.7),
    c("Central African Republic", "Bangui", 4.4, 18.6),
    c("Chad", "N'Djamena", 12.1, 15.0),
    c("Comoros", "Moroni", -11.7, 43.3),
    c("Congo", "Brazzaville", -4.3, 15.3),
    c("DR Congo", "Kinshasa", -4.3, 15.3),
    c("Cote d'Ivoire", "Abidjan", 5.3, -4.0),
    c("Djibouti", "Djibouti City", 11.6, 43.1),
    c("Egypt", "Cairo", 30.0, 31.2),
    c("Equatorial Guinea", "Malabo", 3.75, 8.8),
    c("Eritrea", "Asmara", 15.3, 38.9),
    c("Eswatini", "Mbabane", -26.3, 31.1),
    c("Ethiopia", "Addis Ababa", 9.0, 38.7),
    c("Gabon", "Libreville", 0.4, 9.5),
    c("Gambia", "Banjul", 13.45, -16.6),
    c("Ghana", "Accra", 5.6, -0.2),
    c("Guinea", "Conakry", 9.6, -13.6),
    c("Guinea-Bissau", "Bissau", 11.9, -15.6),
    c("Kenya", "Nairobi", -1.3, 36.8),
    c("Lesotho", "Maseru", -29.3, 27.5),
    c("Liberia", "Monrovia", 6.3, -10.8),
    c("Libya", "Tripoli", 32.9, 13.2),
    c("Madagascar", "Antananarivo", -18.9, 47.5),
    c("Malawi", "Lilongwe", -14.0, 33.8),
    c("Mali", "Bamako", 12.6, -8.0),
    c("Mauritania", "Nouakchott", 18.1, -16.0),
    c("Mauritius", "Port Louis", -20.2, 57.5),
    c("Morocco", "Marrakech", 31.6, -8.0),
    c("Mozambique", "Maputo", -25.9, 32.6),
    c("Namibia", "Windhoek", -22.6, 17.1),
    c("Niger", "Niamey", 13.5, 2.1),
    c("Nigeria", "Lagos", 6.5, 3.4),
    c("Rwanda", "Kigali", -1.95, 30.1),
    c("Sao Tome and Principe", "Sao Tome", 0.3, 6.7),
    c("Senegal", "Dakar", 14.7, -17.4),
    c("Seychelles", "Victoria", -4.6, 55.5),
    c("Sierra Leone", "Freetown", 8.5, -13.2),
    c("Somalia", "Mogadishu", 2.0, 45.3),
    c("South Africa", "Cape Town", -33.9, 18.4),
    c("South Sudan", "Juba", 4.85, 31.6),
    c("Sudan", "Khartoum", 15.6, 32.5),
    c("Tanzania", "Zanzibar", -6.2, 39.2),
    c("Togo", "Lome", 6.1, 1.2),
    c("Tunisia", "Tunis", 36.8, 10.2),
    c("Uganda", "Kampala", 0.3, 32.6),
    c("Zambia", "Livingstone", -17.85, 25.85),
    c("Zimbabwe", "Harare", -17.8, 31.05),
    // Asia
    c("Afghanistan", "Kabul", 34.5, 69.2),
    c("Armenia", "Yerevan", 40.2, 44.5),
    c("Azerbaijan", "Baku", 40.4, 49.9),
    c("Bahrain", "Manama", 26.2, 50.6),
    c("Bangladesh", "Dhaka", 23.8, 90.4),
    c("Bhutan", "Thimphu", 27.5, 89.6),
    c("Brunei", "Bandar Seri Begawan", 4.9, 114.9),
    c("Cambodia", "Siem Reap", 13.4, 103.9),
    c("China", "Shanghai", 31.2, 121.5),
    c("Cyprus", "Limassol", 34.7, 33.0),
    c("Georgia", "Tbilisi", 41.7, 44.8),
    c("India", "Jaipur", 26.9, 75.8),
    c("Indonesia", "Jakarta", -6.2, 106.8),
    c("Iran", "Tehran", 35.7, 51.4),
    c("Iraq", "Baghdad", 33.3, 44.4),
    c("Israel", "Tel Aviv", 32.1, 34.8),
    c("Japan", "Kyoto", 35.0, 135.8),
    c("Jordan", "Amman", 31.95, 35.9),
    c("Kazakhstan", "Almaty", 43.2, 76.9),
    c("Kuwait", "Kuwait City", 29.4, 48.0),
    c("Kyrgyzstan", "Bishkek", 42.9, 74.6),
    c("Laos", "Luang Prabang", 19.9, 102.1),
    c("Lebanon", "Beirut", 33.9, 35.5),
    c("Malaysia", "Kuala Lumpur", 3.1, 101.7),
    c("Maldives", "Male", 4.2, 73.5),
    c("Mongolia", "Ulaanbaatar", 47.9, 106.9),
    c("Myanmar", "Yangon", 16.8, 96.2),
    c("Nepal", "Kathmandu", 27.7, 85.3),
    c("North Korea", "Pyongyang", 39.0, 125.75),
    c("Oman", "Muscat", 23.6, 58.4),
    c("Pakistan", "Lahore", 31.5, 74.3),
    c("Philippines", "Manila", 14.6, 121.0),
    c("Qatar", "Doha", 25.3, 51.5),
    c("Saudi Arabia", "Riyadh", 24.7, 46.7),
    c("Singapore", "Singapore", 1.35, 103.8),
    c("South Korea", "Seoul", 37.6, 127.0),
    c("Sri Lanka", "Colombo", 6.9, 79.9),
    c("Syria", "Damascus", 33.5, 36.3),
    c("Tajikistan", "Dushanbe", 38.6, 68.8),
    c("Thailand", "Chiang Mai", 18.8, 99.0),
    c("Timor-Leste", "Dili", -8.6, 125.6),
    c("Turkey", "Istanbul", 41.0, 29.0),
    c("Turkmenistan", "Ashgabat", 37.95, 58.4),
    c("United Arab Emirates", "Dubai", 25.2, 55.3),
    c("Uzbekistan", "Samarkand", 39.65, 66.95),
    c("Vietnam", "Hanoi", 21.0, 105.85),
    c("Yemen", "Sanaa", 15.4, 44.2),
    // Europe
    c("Albania", "Tirana", 41.3, 19.8),
    c("Andorra", "Andorra la Vella", 42.5, 1.5),
    c("Austria", "Vienna", 48.2, 16.4),
    c("Belarus", "Minsk", 53.9, 27.6),
    c("Belgium", "Brussels", 50.85, 4.35),
    c("Bosnia and Herzegovina", "Sarajevo", 43.85, 18.4),
    c("Bulgaria", "Sofia", 42.7, 23.3),
    c("Croatia", "Dubrovnik", 42.65, 18.1),
    c("Czechia", "Prague", 50.1, 14.4),
    c("Denmark", "Copenhagen", 55.7, 12.6),
    c("Estonia", "Tallinn", 59.4, 24.75),
    c("Finland", "Helsinki", 60.2, 24.9),
    c("France", "Paris", 48.85, 2.35),
    c("Germany", "Berlin", 52.5, 13.4),
    c("Greece", "Athens", 38.0, 23.7),
    c("Hungary", "Budapest", 47.5, 19.05),
    c("Iceland", "Reykjavik", 64.15, -21.9),
    c("Ireland", "Dublin", 53.35, -6.3),
    c("Italy", "Rome", 41.9, 12.5),
    c("Latvia", "Riga", 56.95, 24.1),
    c("Liechtenstein", "Vaduz", 47.1, 9.5),
    c("Lithuania", "Vilnius", 54.7, 25.3),
    c("Luxembourg", "Luxembourg City", 49.6, 6.1),
    c("Malta", "Valletta", 35.9, 14.5),
    c("Moldova", "Chisinau", 47.0, 28.9),
    c("Monaco", "Monaco", 43.7, 7.4),
    c("Montenegro", "Kotor", 42.4, 18.8),
    c("Netherlands", "Amsterdam", 52.4, 4.9),
    c("North Macedonia", "Skopje", 42.0, 21.4),
    c("Norway", "Oslo", 59.9, 10.75),
    c("Poland", "Krakow", 50.1, 19.9),
    c("Portugal", "Lisbon", 38.7, -9.1),
    c("Romania", "Bucharest", 44.4, 26.1),
    c("Russia", "Moscow", 55.75, 37.6),
    c("San Marino", "San Marino", 43.9, 12.45),
    c("Serbia", "Belgrade", 44.8, 20.5),
    c("Slovakia", "Bratislava", 48.15, 17.1),
    c("Slovenia", "Ljubljana", 46.05, 14.5),
    c("Spain", "Barcelona", 41.4, 2.2),
    c("Sweden", "Stockholm", 59.3, 18.1),
    c("Switzerland", "Zurich", 47.4, 8.5),
    c("Ukraine", "Kyiv", 50.45, 30.5),
    c("United Kingdom", "London", 51.5, -0.1),
    c("Vatican City", "Vatican City", 41.9, 12.45),
    // Americas
    c("Antigua and Barbuda", "St John's", 17.1, -61.85),
    c("Argentina", "Buenos Aires", -34.6, -58.4),
    c("Bahamas", "Nassau", 25.05, -77.35),
    c("Barbados", "Bridgetown", 13.1, -59.6),
    c("Belize", "Belize City", 17.5, -88.2),
    c("Bolivia", "La Paz", -16.5, -68.15),
    c("Brazil", "Rio de Janeiro", -22.9, -43.2),
    c("Canada", "Vancouver", 49.3, -123.1),
    c("Chile", "Santiago", -33.45, -70.65),
    c("Colombia", "Cartagena", 10.4, -75.5),
    c("Costa Rica", "San Jose", 9.9, -84.1),
    c("Cuba", "Havana", 23.1, -82.4),
    c("Dominica", "Roseau", 15.3, -61.4),
    c("Dominican Republic", "Santo Domingo", 18.5, -69.9),
    c("Ecuador", "Quito", -0.2, -78.5),
    c("El Salvador", "San Salvador", 13.7, -89.2),
    c("Grenada", "St George's", 12.05, -61.75),
    c("Guatemala", "Antigua Guatemala", 14.55, -90.75),
    c("Guyana", "Georgetown", 6.8, -58.15),
    c("Haiti", "Port-au-Prince", 18.55, -72.35),
    c("Honduras", "Roatan", 16.3, -86.5),
    c("Jamaica", "Kingston", 18.0, -76.8),
    c("Mexico", "Mexico City", 19.4, -99.1),
    c("Nicaragua", "Granada", 11.9, -85.95),
    c("Panama", "Panama City", 9.0, -79.5),
    c("Paraguay", "Asuncion", -25.3, -57.6),
    c("Peru", "Cusco", -13.5, -72.0),
    c("Saint Kitts and Nevis", "Basseterre", 17.3, -62.7),
    c("Saint Lucia", "Castries", 14.0, -61.0),
    c("Saint Vincent and the Grenadines", "Kingstown", 13.15, -61.2),
    c("Suriname", "Paramaribo", 5.85, -55.2),
    c("Trinidad and Tobago", "Port of Spain", 10.65, -61.5),
    c("United States", "New York", 40.7, -74.0),
    c("Uruguay", "Montevideo", -34.9, -56.2),
    c("Venezuela", "Caracas", 10.5, -66.9),
    // Oceania
    c("Australia", "Sydney", -33.9, 151.2),
    c("Fiji", "Nadi", -17.8, 177.4),
    c("Kiribati", "Tarawa", 1.35, 173.0),
    c("Marshall Islands", "Majuro", 7.1, 171.4),
    c("Micronesia", "Pohnpei", 6.9, 158.2),
    c("Nauru", "Yaren", -0.5, 166.9),
    c("New Zealand", "Queenstown", -45.0, 168.7),
    c("Palau", "Koror", 7.3, 134.5),
    c("Papua New Guinea", "Port Moresby", -9.45, 147.2),
    c("Samoa", "Apia", -13.8, -171.8),
    c("Solomon Islands", "Honiara", -9.4, 160.0),
    c("Tonga", "Nuku'alofa", -21.1, -175.2),
    c("Tuvalu", "Funafuti", -8.5, 179.2),
    c("Vanuatu", "Port Vila", -17.7, 168.3),
    // Not UN members
    c("Palestine", "Bethlehem", 31.7, 35.2),
    c("Taiwan", "Taipei", 25.0, 121.5),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_196_distinct_countries() {
        assert_eq!(COUNTRIES.len(), 196);
        let mut names: Vec<String> = COUNTRIES.iter().map(|c| c.name.to_lowercase()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 196);
    }

    #[test]
    fn coordinates_are_on_earth() {
        for c in COUNTRIES {
            assert!((-90.0..=90.0).contains(&c.lat) && (-180.0..=180.0).contains(&c.lon), "{}", c.name);
            assert!(!c.city.is_empty(), "{}", c.name);
        }
    }

    #[test]
    fn find_ignores_case_and_padding() {
        assert_eq!(find(" japan ").unwrap().city, "Kyoto");
        assert!(find("Atlantis").is_none());
    }

    #[test]
    fn flight_hours_are_plausible() {
        // Dubai to Bali is roughly 7,600 km; London to New York roughly 5,600 km.
        let dxb_dps = flight_hours(25.2, 55.3, -8.65, 115.13);
        assert!((9.0..11.0).contains(&dxb_dps), "{dxb_dps}");
        let lon_nyc = flight_hours(51.5, -0.1, 40.7, -74.0);
        assert!((7.0..8.5).contains(&lon_nyc), "{lon_nyc}");
        // Symmetric, and crossing the date line takes the short way round.
        assert_eq!(flight_hours(1.0, 2.0, 3.0, 4.0), flight_hours(3.0, 4.0, 1.0, 2.0));
        assert!(flight_hours(-17.8, 177.4, -13.8, -171.8) < 3.0, "Fiji to Samoa");
        // A jet is always quicker, by at least the half hour of saved waiting.
        assert!(jet_hours(25.2, 55.3, -8.65, 115.13) < dxb_dps - 0.5);
    }
}
