# AI Director V2 — Phase 2B.4 Long-Video MOBA Ground Truth Manifest (102.4m)

- **Status:** `FROZEN — OWNER CONFIRMED IN-GAME VARIATIVE GAMEPLAY (2026-11-27)`
- **Source Video:** `D:\clipforge_ab_work\sources\long_moba_uE1jSLv-g0Y.mp4` (`6142.0s` / `102.4m`, R7 Tatsumaki)
- **SHA-256:** `7A30806A1FC1B538F9CD518343DB225FFADC175299473D1D54BD2BAE47ED05A3`
- **VTT Reference:** `D:\clipforge_ab_work\sources\long_moba_uE1jSLv-g0Y.id.vtt`
- **Interval Convention:** Half-open `[start, end)` in seconds.

---

## 1. Positive Ground Truth (**10 Events**, All Visually & Owner-Verified In-Game)

| ID | Review ID | Description | Event Core `[start, end)` | Context Window `[start, end)` |
| :--- | :--- | :--- | :--- | :--- |
| `lm_11` | `long_review_01` | Lord teamfight & ulti Karmila | `[250.0, 268.0)` | `[245.0, 275.0)` |
| `lm_12` | `long_review_02` | Turtle contest & jungle invaded | `[1082.0, 1098.0)` | `[1075.0, 1105.0)` |
| `lm_10` | `long_review_03` | Ketarik Belerick & nyaris ulti | `[5425.0, 5445.0)` | `[5418.0, 5450.0)` |
| `lm_08` | `long_review_04` | Comeback 3 orang | `[4268.0, 4284.0)` | `[4262.0, 4292.0)` |
| `lm_05` | `long_review_05` | Turret / duel outplay | `[2450.0, 2468.0)` | `[2445.0, 2475.0)` |
| `lm_13` | `long_review_06` | Lord contest late game | `[1545.0, 1563.0)` | `[1540.0, 1570.0)` |
| `lm_14` | `long_review_07` | Kill / laser turtle gank | `[2290.0, 2308.0)` | `[2285.0, 2315.0)` |
| `lm_15` | `long_review_08` | Jungle duel & airborne | `[4015.0, 4033.0)` | `[4010.0, 4040.0)` |
| `lm_03` | `long_review_09` | Lord contest & clutch teamfight | `[1312.0, 1332.0)` | `[1305.0, 1336.0)` |
| `lm_06` | `long_review_10` | Tawa & combo kecekek / gigitan rabies | `[3096.0, 3114.0)` | `[3090.0, 3120.0)` |

---

## 2. Negative Controls & Known Non-Gameplay Lobby/Draft Audit Segments

| ID | Range `[start, end)` | Type | Notes |
| :--- | :--- | :--- | :--- |
| `neg_lm_1` | `[3558.0, 3573.0)` | CTA Follow / Subscribe | VTT: `"difollow dulu engak sih yang TikTok yang YT subscribe nyalain lonceng"` |
| `neg_lm_2` | `[6106.0, 6142.0)` | Closing Outro | VTT: `"Thank you guys sudah nonton. Sampai jumpa... Bye bye... Asalamualaikum."` |
| `lobby_1` | `[135.0, 165.0)` | Post-match scoreboard | Visually confirmed via explorer thumbnail (`long_review_06` pre-replace) |
| `lobby_2` | `[664.0, 694.0)` | Draft pick / hero select | Visually confirmed via explorer thumbnail (`long_review_01` pre-replace) |
| `lobby_3` | `[1814.0, 1842.0)` | Draft pick / hero select | Visually confirmed via explorer thumbnail (`long_review_02` pre-replace) |
| `lobby_4` | `[3710.0, 3738.0)` | Lobby / match screen | Visually confirmed via explorer thumbnail (`long_review_08` pre-replace) |
| `lobby_5` | `[4968.0, 4998.0)` | Lobby / match screen | Visually confirmed via explorer thumbnail (`long_review_07` pre-replace) |
