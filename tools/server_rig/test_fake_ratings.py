"""Tests of the invented rating service."""

import fake_ratings


def test_a_path_names_its_api_and_all_steam_ids() -> None:
    assert fake_ratings.split_path("/elo/bn,map_based/76561190000000001+76561190000000002") == (
        "elo/bn,map_based",
        ["76561190000000001", "76561190000000002"],
    )


def test_a_path_without_a_numeric_id_is_not_a_request() -> None:
    assert fake_ratings.split_path("/elo/not-an-id") is None
    assert fake_ratings.split_path("/elo") is None


def test_the_response_holds_the_players_and_the_playerinfo_of_every_id() -> None:
    status, body = fake_ratings.response_for("/elo/76561190000000001+76561190000000002")

    assert status == 200
    assert [player["steamid"] for player in body["players"]] == ["76561190000000001", "76561190000000002"]
    assert set(body["playerinfo"]) == {"76561190000000001", "76561190000000002"}
    assert body["playerinfo"]["76561190000000001"]["privacy"] == "public"


def test_the_ratings_of_both_views_agree() -> None:
    _, body = fake_ratings.response_for("/elo/76561190000000001")

    player = body["players"][0]
    ratings = body["playerinfo"]["76561190000000001"]["ratings"]
    assert all(player[gametype] == ratings[gametype] for gametype in fake_ratings.GAMETYPES)


def test_the_same_request_gives_the_same_ratings() -> None:
    assert fake_ratings.response_for("/elo/76561190000000001") == fake_ratings.response_for("/elo/76561190000000001")


def test_the_apis_rate_a_player_differently() -> None:
    assert fake_ratings.player_ratings("elo", "76561190000000001") != fake_ratings.player_ratings(
        "elo_b", "76561190000000001"
    )


def test_the_ratings_stay_in_the_range_of_real_elo_values() -> None:
    ratings = fake_ratings.player_ratings("elo", "76561190000000001")

    assert all(
        fake_ratings.LOWEST_ELO <= entry["elo"] < fake_ratings.LOWEST_ELO + fake_ratings.ELO_SPAN
        for entry in ratings.values()
    )


def test_an_alias_request_gets_an_empty_list() -> None:
    assert fake_ratings.response_for("/aliases/76561190000000001.json") == (200, {"aliases": []})


def test_an_unknown_path_is_a_404() -> None:
    assert fake_ratings.response_for("/")[0] == 404
