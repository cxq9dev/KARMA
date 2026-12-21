/*
 * karma_mp_proto.h — Cleanroom C99 Wire Protocol Header for MYCP v3 + MYRL v1
 *
 * Complete, self-contained, zero-allocation C99 wire protocol header that is
 * byte-for-byte ABI-compatible with the Rust `karma-mp-proto` crate:
 *   - All 10 MYCP v3 co-op gameplay packet kinds (1..=10)
 *   - All 16 MYRL v1 room rendezvous & transparent relay messages (1..=16)
 *   - Wave 4 additive MYRL v1 STUN / NAT hole-punch / multi-region messages (17..=19)
 *
 * Target architectures: x86-64 / ARM64 little-endian (Windows, Linux, FreeBSD/Prospero).
 * Zero external dependencies beyond standard C99 headers (<stdbool.h>, <stddef.h>,
 * <stdint.h>, <string.h>) — no <math.h>, no dynamic allocation, strict-aliasing safe.
 *
 * License: MIT
 */

#ifndef KARMA_MP_PROTO_H
#define KARMA_MP_PROTO_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Portable compile-time size assertion valid in C99, C11+, and C++11+. */
#if defined(__cplusplus) && (__cplusplus >= 201103L)
#define KARMA_STATIC_ASSERT(cond, name) static_assert((cond), #name)
#elif defined(__STDC_VERSION__) && (__STDC_VERSION__ >= 201112L)
#define KARMA_STATIC_ASSERT(cond, name) _Static_assert((cond), #name)
#else
#define KARMA_STATIC_ASSERT(cond, name) typedef char karma_static_assert_##name[(cond) ? 1 : -1]
#endif

#if defined(_MSC_VER)
#define KARMA_PACK_BEGIN __pragma(pack(push, 1))
#define KARMA_PACK_END   __pragma(pack(pop))
#define KARMA_PACKED
#else
#define KARMA_PACK_BEGIN
#define KARMA_PACK_END
#define KARMA_PACKED __attribute__((packed))
#endif

/* =========================================================================
 * Protocol Magic, Revisions, and Global Caps
 * ========================================================================= */

#define MYCP_MAGIC_0            ((uint8_t)'M')
#define MYCP_MAGIC_1            ((uint8_t)'Y')
#define MYCP_MAGIC_2            ((uint8_t)'C')
#define MYCP_MAGIC_3            ((uint8_t)'P')
#define MYCP_PROTO_VER          3u

#define MYRL_MAGIC_0            ((uint8_t)'M')
#define MYRL_MAGIC_1            ((uint8_t)'Y')
#define MYRL_MAGIC_2            ((uint8_t)'R')
#define MYRL_MAGIC_3            ((uint8_t)'L')
#define MYRL_PROTO_VER          1u

#define MYCP_MAX_UDP_PAYLOAD    1200u
#define MYCP_MAX_PEERS          8u
#define MYCP_DEFAULT_PORT       7788u
#define MYRL_DEFAULT_PORT       7799u
#define MYRL_VPS_DEFAULT_PORT   27019u

#define MYCP_MAX_WORLD_COORD    100000.0f
#define MYCP_MAX_WORLD_VEL      1000.0f

#define MYCP_STATE_PACKET_SIZE  160u
#define MYCP_WORLD_ENTRY_SIZE   32u
#define MYCP_SPOONER_PROP_SIZE  32u
#define MYRL_WIRE_ADDR_SIZE     20u
#define MYRL_PEER_ENDPOINT_SIZE 52u
#define MYRL_HEADER_SIZE        8u
#define MYRL_MAX_INNER_PAYLOAD  1160u
#define MYRL_STUN_PROBE_SIZE    16u
#define MYRL_STUN_REFLECT_SIZE  40u
#define MYRL_PUNCH_SYNC_SIZE    40u

/* =========================================================================
 * Platform Tags & MYCP v3 Packet Discriminants (1..=10)
 * ========================================================================= */

#define MYCP_PLATFORM_UNKNOWN       0u
#define MYCP_PLATFORM_PC_WINDOWS    1u
#define MYCP_PLATFORM_PS5_PROSPERO  2u
#define MYCP_PLATFORM_LINUX_PROTON  3u

#define MYCP_PKT_HELLO          1u
#define MYCP_PKT_STATE          2u
#define MYCP_PKT_BYE            3u
#define MYCP_PKT_EVENT          4u
#define MYCP_PKT_WORLD_SYNC     5u
#define MYCP_PKT_STATE_BAG      6u
#define MYCP_PKT_STORY_SYNC     7u
#define MYCP_PKT_PARTY_SYNC     8u
#define MYCP_PKT_CHAT           9u
#define MYCP_PKT_KILL_NOTICE    10u

/* State header flags */
#define MYCP_FLAG_IN_VEHICLE    (1u << 0)
#define MYCP_FLAG_IS_HOST       (1u << 1)
#define MYCP_FLAG_SYNC_WORLD    (1u << 2)
#define MYCP_FLAG_PASSENGER     (1u << 3)
#define MYCP_FLAG_FRIENDLY_FIRE (1u << 4)
#define MYCP_FLAG_STORY_COOP    (1u << 5)
#define MYCP_FLAG_FAIR_PLAY_NO_GODMODE (1u << 6)
#define MYCP_FLAG_EMPTY_WORLD   (1u << 7)
#define MYCP_FLAG_WORLD_POLICY_AUTH (1u << 8)

/* Locomotion & combat action flags */
#define MYCP_ACT_WALK           (1u << 0)
#define MYCP_ACT_RUN            (1u << 1)
#define MYCP_ACT_SPRINT         (1u << 2)
#define MYCP_ACT_CROUCH         (1u << 3)
#define MYCP_ACT_AIM            (1u << 4)
#define MYCP_ACT_FIRE           (1u << 5)
#define MYCP_ACT_JUMP           (1u << 6)
#define MYCP_ACT_RAGDOLL        (1u << 7)
#define MYCP_ACT_IN_VEH         (1u << 8)
#define MYCP_ACT_PASSENGER      (1u << 9)
#define MYCP_ACT_PRONE          (1u << 10)
#define MYCP_ACT_DEAD           (1u << 11)
#define MYCP_ACT_IN_CUTSCENE    (1u << 12)
#define MYCP_ACT_RELOAD         (1u << 13)
#define MYCP_ACT_MELEE          (1u << 14)
#define MYCP_ACT_IN_INTERIOR    (1u << 15)

/* Extended ped action bits (mirrored into header flags bits 13..=15) */
#define MYCP_EXT_ACT_CLIMB      (1u << 0)
#define MYCP_EXT_ACT_SWIM       (1u << 1)
#define MYCP_EXT_ACT_SITTING    (1u << 2)

/* Ped stance values */
#define MYCP_STANCE_STAND       0u
#define MYCP_STANCE_CROUCH      1u
#define MYCP_STANCE_PRONE       2u

/* Vehicle telemetry flags */
#define MYCP_VEH_FLAG_HEADLIGHTS    (1u << 0)
#define MYCP_VEH_FLAG_HIGH_BEAMS    (1u << 1)
#define MYCP_VEH_FLAG_SIREN         (1u << 2)
#define MYCP_VEH_FLAG_HORN          (1u << 3)
#define MYCP_VEH_FLAG_HANDBRAKE     (1u << 4)
#define MYCP_VEH_FLAG_BRAKE_LIGHTS  (1u << 5)
#define MYCP_VEH_FLAG_ENGINE_ON     (1u << 6)
#define MYCP_VEH_FLAG_REVERSE_GEAR  (1u << 7)
#define MYCP_VEH_FLAG_DOOR_FL       (1u << 8)
#define MYCP_VEH_FLAG_DOOR_FR       (1u << 9)
#define MYCP_VEH_FLAG_DOOR_RL       (1u << 10)
#define MYCP_VEH_FLAG_DOOR_RR       (1u << 11)
#define MYCP_VEH_FLAG_DOOR_HOOD     (1u << 12)
#define MYCP_VEH_FLAG_DOOR_TRUNK    (1u << 13)
#define MYCP_VEH_FLAG_DOORS_MASK    0x3F00u
#define MYCP_VEH_FLAG_ROOF_DOWN     (1u << 14)
#define MYCP_VEH_FLAG_SIREN_MUTED   (1u << 15)

/* Backward-compatible 8-bit burst-tire bitmask (wire byte 159) */
#define MYCP_TIRE_BIT_FL            (1u << 0)
#define MYCP_TIRE_BIT_FR            (1u << 1)
#define MYCP_TIRE_BIT_ML            (1u << 2)
#define MYCP_TIRE_BIT_MR            (1u << 3)
#define MYCP_TIRE_BIT_RL            (1u << 4)
#define MYCP_TIRE_BIT_RR            (1u << 5)
#define MYCP_TIRE_BIT_EXT6          (1u << 6)
#define MYCP_TIRE_BIT_EXT7          (1u << 7)
#define MYCP_TIRE_MASK_ALL          0xFFu

/* Backward-compatible 6-bit door/hood/trunk open bitmask (wire byte 158, mirrored with veh_flags 8..13) */
#define MYCP_DOOR_BIT_FL            (1u << 0)
#define MYCP_DOOR_BIT_FR            (1u << 1)
#define MYCP_DOOR_BIT_RL            (1u << 2)
#define MYCP_DOOR_BIT_RR            (1u << 3)
#define MYCP_DOOR_BIT_HOOD          (1u << 4)
#define MYCP_DOOR_BIT_TRUNK         (1u << 5)
#define MYCP_DOOR_MASK_ALL          0x3Fu
#define MYCP_VEH_ORIENT_DEADBAND_RAD 0.08f
#define MYCP_VEH_ORIENT_DEADBAND_DEG 4.6f

/* Event kinds (PKT_EVENT = 4) */
#define MYCP_EVT_WEAPON_SHOT           1u
#define MYCP_EVT_EXPLOSION             2u
#define MYCP_EVT_QUICK_CHAT            3u
#define MYCP_EVT_TELEPORT_INVITE       4u
#define MYCP_EVT_DAMAGE_HIT            5u
#define MYCP_EVT_EMOTE_TRIGGER         6u
#define MYCP_EVT_SUMMON_ALL            7u
#define MYCP_EVT_WORLD_NPC_DAMAGE      8u
#define MYCP_EVT_WORLD_NPC_COMBAT_STATE 9u
#define MYCP_EVT_CUTSCENE_START        10u
#define MYCP_EVT_CUTSCENE_SYNC         11u
#define MYCP_EVT_CUTSCENE_END          12u
#define MYCP_EVT_VEH_RADIO             13u
#define MYCP_EVT_GUNSHOT               14u
#define MYCP_EVT_EXPLOSION_EX          15u
#define MYCP_EVT_MISSION_OBJECTIVE     16u
#define MYCP_EVT_QCHAT_MAX_SENDER      12u
#define MYCP_EVT_QCHAT_MAX_TEXT        48u

/* World sync NPC priority & combat flags (Wave 9 + Stage 2 v4.0.0 Mission Entity Priority) */
#define MYCP_WS_PED_FLAG_MISSION       (1u << 0)
#define MYCP_WS_PED_FLAG_HOSTILE       (1u << 1)
#define MYCP_WS_PED_FLAG_IN_COMBAT     (1u << 2)
#define MYCP_WS_PED_FLAG_ARMED         (1u << 3)
#define MYCP_WS_PED_FLAG_DEAD          (1u << 4)
#define MYCP_WORLD_ENT_FLAG_MISSION    (1u << 7)
#define MYCP_WORLD_SYNC_MAX_DIST_M     100.0f

/* World sync caps (PKT_WORLD_SYNC = 5; up to 64 vehs + 64 peds = 128 total via <= 36-entity MTU chunks) */
#define MYCP_WORLD_SYNC_MAX_PER_PACKET 36u
#define MYCP_WORLD_SYNC_MAX_VEHS       64u
#define MYCP_WORLD_SYNC_MAX_PEDS       64u
#define MYCP_WORLD_SYNC_MAX_TOTAL      128u

/* State bag kinds, flags & caps (PKT_STATE_BAG = 6) */
#define MYCP_BAG_PED_APPEARANCE     1u
#define MYCP_BAG_VEH_APPEARANCE     2u
#define MYCP_BAG_PLAYER_META        3u
#define MYCP_BAG_FLAG_RETRANSMIT    (1u << 0)
#define MYCP_BAG_FLAG_FULL_SNAPSHOT (1u << 1)
#define MYCP_MAX_PED_OUTFIT_ITEMS   64u
#define MYCP_MAX_VEH_MOD_ITEMS      24u
#define MYCP_MAX_PLAYER_META_NAME   24u

#define MYCP_VEH_NEON_LEFT          (1u << 0)
#define MYCP_VEH_NEON_RIGHT         (1u << 1)
#define MYCP_VEH_NEON_FRONT         (1u << 2)
#define MYCP_VEH_NEON_BACK          (1u << 3)
#define MYCP_VEH_PAINT_HAS_PRIMARY  (1u << 4)
#define MYCP_VEH_PAINT_HAS_SECOND   (1u << 5)
#define MYCP_VEH_PAINT_HAS_PEARL    (1u << 6)
#define MYCP_VEH_PAINT_HAS_WHEEL    (1u << 7)

#define MYCP_PARTY_ROLE_MEMBER       0u
#define MYCP_PARTY_ROLE_HOST_CROWN   1u
#define MYCP_PARTY_ROLE_STORY_LEADER 2u
#define MYCP_PARTY_ROLE_RACE_LEADER  3u

/* Story sync kinds & retry modes (PKT_STORY_SYNC = 7) */
#define MYCP_STORY_MISSION_STATE        1u
#define MYCP_STORY_CUTSCENE_SKIP_VOTE   2u
#define MYCP_STORY_MISSION_ENEMY_HIT    3u
#define MYCP_STORY_MISSION_RETRY_SYNC   4u
#define MYCP_STORY_MISSION_VEHICLE_SYNC 5u

#define MYCP_RETRY_CHECKPOINT           0u
#define MYCP_RETRY_RESTART_MISSION      1u
#define MYCP_RETRY_ABORT_MISSION        2u

/* Party sync kinds & race phases (PKT_PARTY_SYNC = 8) */
#define MYCP_PARTY_CHAOS_EVENT          1u
#define MYCP_PARTY_RACE_CONTROL         2u
#define MYCP_PARTY_RACE_PROGRESS        3u
#define MYCP_PARTY_TAG_STATE            4u
#define MYCP_PARTY_SPOONER_PROP_BATCH   5u
#define MYCP_MAX_SPOONER_PROPS          16u

#define MYCP_RACE_PHASE_IDLE            0u
#define MYCP_RACE_PHASE_COUNTDOWN       1u
#define MYCP_RACE_PHASE_LIVE            2u
#define MYCP_RACE_PHASE_FINISHED        3u

/* Chat caps & flags (PKT_CHAT = 9) */
#define MYCP_CHAT_FLAG_EMOTE            (1u << 0)
#define MYCP_CHAT_FLAG_SYSTEM           (1u << 1)
#define MYCP_MAX_CHAT_NAME_BYTES        24u
#define MYCP_MAX_CHAT_TEXT_BYTES        120u

/* Kill notice flags & caps (PKT_KILL_NOTICE = 10) */
#define MYCP_KILL_FLAG_PVP              (1u << 0)
#define MYCP_KILL_FLAG_HEADSHOT         (1u << 1)
#define MYCP_MAX_KILL_NAME_BYTES        24u
#define MYCP_MAX_KILL_WEAPON_BYTES      24u

/* =========================================================================
 * MYRL v1 Relay Message Kinds (1..=16 core + 17..=19 Wave 4 STUN/NAT)
 * ========================================================================= */

#define MYRL_MSG_CREATE_ROOM        1u
#define MYRL_MSG_ROOM_CREATED       2u
#define MYRL_MSG_JOIN_ROOM          3u
#define MYRL_MSG_ROOM_JOINED        4u
#define MYRL_MSG_PEER_INTRO         5u
#define MYRL_MSG_RELAY_FORWARD      6u
#define MYRL_MSG_HEARTBEAT          7u
#define MYRL_MSG_LEAVE_ROOM         8u
#define MYRL_MSG_ROOM_ERROR         9u
#define MYRL_MSG_LIST_PUBLIC_ROOMS  10u
#define MYRL_MSG_PUBLIC_ROOMS       11u
#define MYRL_MSG_SET_ROOM_META      12u
#define MYRL_MSG_KICK_PEER          13u
#define MYRL_MSG_PING               14u
#define MYRL_MSG_PONG               15u
#define MYRL_MSG_PEER_REMOVED       16u
/* Wave 4 additive NAT / STUN / Multi-Region messages (100% MYRL v1 compatible) */
#define MYRL_MSG_STUN_PROBE         17u
#define MYRL_MSG_STUN_REFLECT       18u
#define MYRL_MSG_PUNCH_SYNC         19u

#define MYRL_ROOM_FLAG_PUBLIC        (1u << 0)
#define MYRL_ROOM_FLAG_FAIR_PLAY     (1u << 1)
#define MYRL_ROOM_FLAG_FRIENDLY_FIRE (1u << 2)
#define MYRL_ROOM_FLAG_SYNC_WORLD    (1u << 3)
#define MYRL_ROOM_FLAG_EMPTY_WORLD   (1u << 4)
#define MYRL_ROOM_FLAG_WORLD_POLICY_AUTH (1u << 5)

#define MYRL_MAX_PUBLIC_ROOMS       16u
#define MYRL_MAX_LOBBY_PLAYERS      16u
#define MYRL_MAX_RELAY_NAME_BYTES   23u
#define MYRL_MAX_ROOM_NAME_BYTES    24u
#define MYRL_MAX_HOST_NAME_BYTES    20u
#define MYRL_MAX_ERROR_MSG_BYTES    96u

#define MYRL_ADDR_FAMILY_NONE       0u
#define MYRL_ADDR_FAMILY_V4         4u
#define MYRL_ADDR_FAMILY_V6         6u

#define MYRL_ERR_ROOM_NOT_FOUND     1u
#define MYRL_ERR_ROOM_FULL          2u
#define MYRL_ERR_SERVER_FULL        3u
#define MYRL_ERR_INVALID_PACKET     4u
#define MYRL_ERR_RATE_LIMITED       5u
#define MYRL_ERR_NOT_IN_ROOM        6u
#define MYRL_ERR_KICKED             7u
#define MYRL_ERR_BANNED             8u
#define MYRL_ERR_DUPLICATE_PEER     9u
#define MYRL_ERR_UNAUTHORIZED       10u

/* Wave 4 Multi-Region & NAT Classification Tags */
#define MYRL_REGION_AUTO            0u
#define MYRL_REGION_US_EAST         1u
#define MYRL_REGION_EU_CENTRAL      2u
#define MYRL_REGION_SA              3u
#define MYRL_REGION_AP_EAST         4u
#define MYRL_REGION_CUSTOM          254u
#define MYRL_REGION_LOCAL_LAN       255u

#define MYRL_NAT_UNKNOWN            0u
#define MYRL_NAT_OPEN               1u
#define MYRL_NAT_CONE               2u
#define MYRL_NAT_SEQUENTIAL         3u
#define MYRL_NAT_SYMMETRIC          4u

#define MYRL_STUN_FLAG_WANT_ALT_PORT (1u << 0)

/* =========================================================================
 * Packed Wire Structs (Exact Little-Endian ABI Layouts)
 * ========================================================================= */

KARMA_PACK_BEGIN

/* Exact 160-byte MYCP v3 state packet (PKT_HELLO / PKT_STATE / PKT_BYE). */
typedef struct KARMA_PACKED mycp_state_wire_t {
    uint8_t  magic[4];            /*   0..4  : "MYCP" */
    uint8_t  version;             /*   4     : 3 */
    uint8_t  kind;                /*   5     : 1=HELLO, 2=STATE, 3=BYE */
    uint16_t flags;               /*   6..8  : MYCP_FLAG_* */
    uint32_t peer_id;             /*   8..12 */
    uint8_t  name[12];            /*  12..24 : UTF-8, zero-padded */
    uint64_t ped_model;           /*  24..32 */
    float    pos[3];              /*  32..44 */
    float    vel[3];              /*  44..56 */
    float    heading_deg;         /*  56..60 */
    uint64_t veh_model;           /*  60..68 */
    float    veh_pos[3];          /*  68..80 */
    float    veh_heading_deg;     /*  80..84 */
    uint32_t weapon_hash;         /*  84..88 */
    int32_t  weather_id;          /*  88..92 */
    uint8_t  hour;                /*  92     : 0..23 */
    uint8_t  minute;              /*  93     : 0..59 */
    uint16_t seq;                 /*  94..96 */
    int16_t  veh_pitch_q;         /*  96..98 : deg * 100 */
    int16_t  veh_roll_q;          /*  98..100: deg * 100 */
    uint8_t  veh_rgb[3];          /* 100..103 */
    int8_t   seat_idx;            /* 103     : -1..7 */
    uint32_t ride_host_peer_id;   /* 104..108 */
    uint16_t action_flags;        /* 108..110: MYCP_ACT_* */
    uint8_t  health_pct;          /* 110     : 0..100 */
    uint8_t  has_veh_rgb;         /* 111     : 0/1 */
    float    aim_pos[3];          /* 112..124 */
    uint32_t tx_stamp_ms;         /* 124..128 */
    /* v3 extension block (bytes 128..160) */
    uint8_t  platform;            /* 128     : MYCP_PLATFORM_* */
    uint8_t  stance;              /* 129     : 0=Stand, 1=Crouch, 2=Prone */
    int16_t  veh_steer_rad_q;     /* 130..132: rad * 10000 */
    int8_t   veh_throttle_brake;  /* 132     : -127..+127 */
    uint8_t  protag_slot;         /* 133     : 0..2 */
    uint16_t veh_flags;           /* 134..136: MYCP_VEH_FLAG_* */
    uint8_t  armor_pct;           /* 136     : 0..100 */
    uint8_t  wanted_level;        /* 137     : 0..5 */
    uint16_t state_bag_rev;       /* 138..140 */
    uint32_t walk_arch_hash;      /* 140..144 */
    uint8_t  room_code[6];        /* 144..150: ASCII or all zeros */
    int16_t  veh_yaw_rate_q;      /* 150..152: deg/s * 10 */
    int16_t  ragdoll_vel_q[3];    /* 152..158: m/s * 100 */
    uint8_t  door_mask;           /* 158     : MYCP_DOOR_BIT_* (bits 0..5, mirrored with veh_flags 8..13) */
    uint8_t  tire_burst_mask;     /* 159     : MYCP_TIRE_BIT_* (bits 0..7, v4.1.0 backward-compatible) */
} mycp_state_wire_t;

/* Compact 32-byte proximity world sync entity entry. */
typedef struct KARMA_PACKED mycp_world_entry_wire_t {
    uint32_t net_id;
    uint64_t model_hash;
    float    pos[3];
    int16_t  heading_q;
    int16_t  vel_q[3];
} mycp_world_entry_wire_t;

/* Compact 32-byte synchronized stunt prop entry. */
typedef struct KARMA_PACKED mycp_spooner_prop_wire_t {
    uint64_t model_hash;
    float    pos[3];
    float    rot_deg[3];
} mycp_spooner_prop_wire_t;

/* Exact 8-byte outfit slot/item or vehicle mod slot/hash pair. */
typedef struct KARMA_PACKED mycp_hash_pair_t {
    uint32_t slot_hash;
    uint32_t value_hash;
} mycp_hash_pair_t;

/* Exact 20-byte IPv4/IPv6 relay wire address. */
typedef struct KARMA_PACKED myrl_wire_addr_t {
    uint8_t  family;              /* 0=None, 4=IPv4, 6=IPv6 */
    uint8_t  reserved;
    uint16_t port;                /* little-endian host port */
    uint8_t  octets[16];          /* IPv4 uses octets[0..4] */
} myrl_wire_addr_t;

/* Exact 52-byte peer endpoint exchanged during room join / NAT hole-punching. */
typedef struct KARMA_PACKED myrl_peer_endpoint_t {
    uint32_t         peer_id;
    uint8_t          platform;
    uint8_t          slot;
    uint16_t         local_lan_port;
    myrl_wire_addr_t public_addr;
    uint8_t          name_len;
    uint8_t          name[23];
} myrl_peer_endpoint_t;

/* Common 8-byte MYRL v1 datagram header. */
typedef struct KARMA_PACKED myrl_header_t {
    uint8_t  magic[4];            /* "MYRL" */
    uint8_t  version;             /* 1 */
    uint8_t  msg_kind;            /* MYRL_MSG_* */
    uint16_t payload_len;         /* little-endian payload byte count */
} myrl_header_t;

/* Exact 16-byte payload of MYRL_MSG_STUN_PROBE (17). */
typedef struct KARMA_PACKED myrl_stun_probe_wire_t {
    uint32_t nonce;               /*   0..4  */
    uint64_t client_ms;           /*   4..12 */
    uint8_t  probe_flags;         /*  12     : MYRL_STUN_FLAG_* */
    uint8_t  reserved[3];         /*  13..16 : 0 */
} myrl_stun_probe_wire_t;

/* Exact 40-byte payload of MYRL_MSG_STUN_REFLECT (18). */
typedef struct KARMA_PACKED myrl_stun_reflect_wire_t {
    uint32_t         nonce;        /*   0..4  */
    uint64_t         client_ms;    /*   4..12 */
    uint8_t          region_id;    /*  12     : MYRL_REGION_* */
    uint8_t          load_pct;     /*  13     : 0..100 */
    uint16_t         active_rooms; /*  14..16 */
    uint16_t         alt_stun_port;/*  16..18 : 0 if disabled */
    uint16_t         reserved;     /*  18..20 : 0 */
    myrl_wire_addr_t observed_addr;/*  20..40 : 20-byte reflected public addr */
} myrl_stun_reflect_wire_t;

/* Exact 40-byte payload of MYRL_MSG_PUNCH_SYNC (19). */
typedef struct KARMA_PACKED myrl_punch_sync_wire_t {
    uint8_t          room_code[6];  /*   0..6  */
    uint8_t          nat_type;      /*   6     : MYRL_NAT_* */
    uint8_t          punch_epoch;   /*   7     */
    uint32_t         sender_peer_id;/*   8..12 */
    uint32_t         target_peer_id;/*  12..16 : 0 = broadcast to room */
    myrl_wire_addr_t local_lan_addr;/*  16..36 : sender RFC1918/ULA endpoint */
    uint32_t         tx_stamp_ms;   /*  36..40 */
} myrl_punch_sync_wire_t;

KARMA_PACK_END

KARMA_STATIC_ASSERT(sizeof(mycp_state_wire_t) == MYCP_STATE_PACKET_SIZE, mycp_state_size_160);
KARMA_STATIC_ASSERT(sizeof(mycp_world_entry_wire_t) == MYCP_WORLD_ENTRY_SIZE, mycp_world_entry_32);
KARMA_STATIC_ASSERT(sizeof(mycp_spooner_prop_wire_t) == MYCP_SPOONER_PROP_SIZE, mycp_spooner_prop_32);
KARMA_STATIC_ASSERT(sizeof(mycp_hash_pair_t) == 8u, mycp_hash_pair_8);
KARMA_STATIC_ASSERT(sizeof(myrl_wire_addr_t) == MYRL_WIRE_ADDR_SIZE, myrl_wire_addr_20);
KARMA_STATIC_ASSERT(sizeof(myrl_peer_endpoint_t) == MYRL_PEER_ENDPOINT_SIZE, myrl_peer_endpoint_52);
KARMA_STATIC_ASSERT(sizeof(myrl_header_t) == MYRL_HEADER_SIZE, myrl_header_8);
KARMA_STATIC_ASSERT(sizeof(myrl_stun_probe_wire_t) == MYRL_STUN_PROBE_SIZE, myrl_stun_probe_16);
KARMA_STATIC_ASSERT(sizeof(myrl_stun_reflect_wire_t) == MYRL_STUN_REFLECT_SIZE, myrl_stun_reflect_40);
KARMA_STATIC_ASSERT(sizeof(myrl_punch_sync_wire_t) == MYRL_PUNCH_SYNC_SIZE, myrl_punch_sync_40);

/* =========================================================================
 * Decoded Host Structs for Variable-Length MYCP v3 & MYRL v1 Packets
 * ========================================================================= */

typedef struct mycp_event_t {
    uint32_t peer_id;
    uint8_t  evt_kind;            /* MYCP_EVT_* */
    union {
        struct {
            float    start[3];
            float    end[3];
            uint32_t weapon_hash;
        } weapon_shot;
        struct {
            float    pos[3];
            uint32_t tag;
        } explosion;
        struct {
            uint8_t sender_len;
            uint8_t text_len;
            char    sender[MYCP_EVT_QCHAT_MAX_SENDER + 1u];
            char    text[MYCP_EVT_QCHAT_MAX_TEXT + 1u];
        } quick_chat;
        struct {
            float pos[3];
        } teleport_invite;
        struct {
            uint32_t target_peer_id;
            float    damage;
            uint32_t weapon_hash;
            uint16_t bone_tag;
            bool     lethal;
        } damage_hit;
        struct {
            uint16_t anim_id;
        } emote_trigger;
        struct {
            float pos[3];
        } summon_all;
        struct {
            uint32_t net_ent_id;
            float    damage;
            uint32_t weapon_hash;
            bool     lethal;
        } world_npc_damage;
        struct {
            uint32_t net_ent_id;
            uint32_t weapon_hash;
            uint8_t  health_pct;
            uint8_t  flags;
        } world_npc_combat_state;
        struct {
            uint32_t scene_hash;
            uint32_t playback_list_hash;
            uint32_t time_ms;
            float    origin[3];
            float    yaw_deg;
        } cutscene_start;
        struct {
            uint32_t scene_hash;
            uint32_t time_ms;
        } cutscene_sync;
        struct {
            uint32_t scene_hash;
        } cutscene_end;
        struct {
            uint32_t station_hash;
            uint32_t veh_net_id;
        } veh_radio;
        struct {
            float    origin[3];
            float    target[3];
            uint32_t weapon_hash;
            float    damage;
        } gunshot;
        struct {
            float   pos[3];
            int32_t explosion_tag;
            float   dmg_scale;
        } explosion_ex;
        struct {
            bool     mission_active;
            uint32_t mission_hash;
            float    objective_pos[3];
            uint32_t blip_sprite;
            uint32_t blip_color;
        } mission_objective;
    } data;
} mycp_event_t;

typedef struct mycp_state_bag_t {
    uint32_t peer_id;
    uint16_t bag_seq;
    uint8_t  bag_kind;            /* MYCP_BAG_* */
    uint8_t  flags;               /* MYCP_BAG_FLAG_* */
    union {
        struct {
            uint64_t         ped_model_hash;
            uint32_t         outfit_hash;
            uint32_t         walk_arch_hash;
            uint8_t          item_count;
            mycp_hash_pair_t items[MYCP_MAX_PED_OUTFIT_ITEMS];
        } ped_appearance;
        struct {
            uint64_t         veh_model_hash;
            uint8_t          primary_rgb[3];
            uint8_t          secondary_rgb[3];
            uint8_t          pearl_rgb[3];
            uint8_t          wheel_rgb[3];
            uint8_t          neon_rgb[3];
            uint8_t          neon_flags;
            uint8_t          plate[8];
            uint32_t         mod_kit;
            uint8_t          mod_count;
            mycp_hash_pair_t mods[MYCP_MAX_VEH_MOD_ITEMS];
        } veh_appearance;
        struct {
            uint8_t platform;
            uint8_t protag_slot;
            bool    friendly_fire;
            uint8_t party_role;
            uint8_t name_len;
            char    display_name[MYCP_MAX_PLAYER_META_NAME + 1u];
        } player_meta;
    } data;
} mycp_state_bag_t;

typedef struct mycp_story_sync_t {
    uint32_t peer_id;
    uint16_t seq;
    uint8_t  msg_kind;            /* MYCP_STORY_* */
    uint8_t  flags;
    union {
        struct {
            uint32_t mission_hash;
            uint16_t stage;
            bool     active;
            bool     cutscene_active;
            uint8_t  wanted_level;
            bool     has_objective;
            uint8_t  partner_protag_slot;
            float    anchor_pos[3];
            float    objective_pos[3];
        } mission_state;
        struct {
            uint32_t mission_hash;
            bool     vote_skip;
            uint8_t  votes_yes;
            uint8_t  votes_needed;
        } cutscene_skip;
        struct {
            uint64_t model_hash;
            float    pos[3];
            float    damage;
            uint32_t weapon_hash;
            bool     lethal;
        } enemy_hit;
        struct {
            uint32_t mission_hash;
            uint8_t  retry_kind;
            uint16_t stage;
        } retry_sync;
        struct {
            uint64_t model_hash;
            float    pos[3];
            float    heading;
            uint32_t net_tag;
        } vehicle_sync;
    } data;
} mycp_story_sync_t;

typedef struct mycp_party_sync_t {
    uint32_t peer_id;
    uint16_t seq;
    uint8_t  msg_kind;            /* MYCP_PARTY_* */
    uint8_t  flags;
    union {
        struct {
            uint8_t  event_id;
            uint32_t seed;
            uint32_t duration_ms;
            uint32_t interval_ms;
        } chaos_event;
        struct {
            uint8_t  phase;
            uint16_t countdown_ms;
            uint32_t race_id;
            float    start_pos[3];
            float    finish_pos[3];
        } race_control;
        struct {
            uint32_t race_id;
            float    dist_to_finish_m;
            uint32_t elapsed_ms;
            bool     finished;
        } race_progress;
        struct {
            bool     active;
            uint16_t transfers;
            uint32_t it_peer_id;
            uint32_t round_rem_ms;
            uint32_t mode_flags;
        } tag_state;
        struct {
            uint32_t                 batch_id;
            uint16_t                 chunk_index;
            uint8_t                  prop_count;
            bool                     clear_existing;
            mycp_spooner_prop_wire_t props[MYCP_MAX_SPOONER_PROPS];
        } spooner_batch;
    } data;
} mycp_party_sync_t;

typedef struct mycp_chat_t {
    uint32_t sender_peer_id;
    uint8_t  platform;
    uint8_t  flags;
    uint16_t seq;
    uint8_t  name_len;
    uint8_t  text_len;
    char     name[MYCP_MAX_CHAT_NAME_BYTES + 1u];
    char     text[MYCP_MAX_CHAT_TEXT_BYTES + 1u];
} mycp_chat_t;

typedef struct mycp_kill_notice_t {
    uint32_t killer_peer_id;
    uint32_t victim_peer_id;
    uint32_t weapon_hash;
    uint8_t  flags;               /* MYCP_KILL_FLAG_* */
    uint8_t  killer_len;
    uint8_t  victim_len;
    uint8_t  weapon_len;
    char     killer[MYCP_MAX_KILL_NAME_BYTES + 1u];
    char     victim[MYCP_MAX_KILL_NAME_BYTES + 1u];
    char     weapon[MYCP_MAX_KILL_WEAPON_BYTES + 1u];
} mycp_kill_notice_t;

typedef struct myrl_public_room_t {
    uint8_t room_code[6];
    uint8_t player_count;
    uint8_t max_players;
    uint8_t flags;                /* MYRL_ROOM_FLAG_* */
    uint8_t name_len;
    uint8_t host_name_len;
    char    name[MYRL_MAX_ROOM_NAME_BYTES + 1u];
    char    host_name[MYRL_MAX_HOST_NAME_BYTES + 1u];
} myrl_public_room_t;

typedef struct myrl_room_joined_t {
    uint8_t              room_code[6];
    uint8_t              assigned_slot;
    uint8_t              peer_count;
    uint32_t             host_peer_id;
    myrl_wire_addr_t     public_addr;
    myrl_peer_endpoint_t peers[MYRL_MAX_LOBBY_PLAYERS];
} myrl_room_joined_t;

typedef struct myrl_relay_forward_view_t {
    uint8_t        room_code[6];
    uint32_t       sender_peer_id;
    uint32_t       target_peer_id;
    const uint8_t *inner_payload;
    size_t         inner_len;
    size_t         total_frame_len;
} myrl_relay_forward_view_t;

/* =========================================================================
 * Endian-Safe Inline Serialization & IEEE-754 Validation Primitives
 * ========================================================================= */

static inline void mycp_put_u16_le(uint8_t *dst, uint16_t v) {
    dst[0] = (uint8_t)(v & 0xFFu);
    dst[1] = (uint8_t)((v >> 8) & 0xFFu);
}

static inline void mycp_put_u32_le(uint8_t *dst, uint32_t v) {
    dst[0] = (uint8_t)(v & 0xFFu);
    dst[1] = (uint8_t)((v >> 8) & 0xFFu);
    dst[2] = (uint8_t)((v >> 16) & 0xFFu);
    dst[3] = (uint8_t)((v >> 24) & 0xFFu);
}

static inline void mycp_put_u64_le(uint8_t *dst, uint64_t v) {
    dst[0] = (uint8_t)(v & 0xFFu);
    dst[1] = (uint8_t)((v >> 8) & 0xFFu);
    dst[2] = (uint8_t)((v >> 16) & 0xFFu);
    dst[3] = (uint8_t)((v >> 24) & 0xFFu);
    dst[4] = (uint8_t)((v >> 32) & 0xFFu);
    dst[5] = (uint8_t)((v >> 40) & 0xFFu);
    dst[6] = (uint8_t)((v >> 48) & 0xFFu);
    dst[7] = (uint8_t)((v >> 56) & 0xFFu);
}

static inline void mycp_put_f32_le(uint8_t *dst, float f) {
    uint32_t bits = 0u;
    memcpy(&bits, &f, sizeof(bits));
    mycp_put_u32_le(dst, bits);
}

static inline uint16_t mycp_get_u16_le(const uint8_t *src) {
    return (uint16_t)((uint16_t)src[0] | ((uint16_t)src[1] << 8));
}

static inline uint32_t mycp_get_u32_le(const uint8_t *src) {
    return (uint32_t)src[0]
        | ((uint32_t)src[1] << 8)
        | ((uint32_t)src[2] << 16)
        | ((uint32_t)src[3] << 24);
}

static inline uint64_t mycp_get_u64_le(const uint8_t *src) {
    return (uint64_t)src[0]
        | ((uint64_t)src[1] << 8)
        | ((uint64_t)src[2] << 16)
        | ((uint64_t)src[3] << 24)
        | ((uint64_t)src[4] << 32)
        | ((uint64_t)src[5] << 40)
        | ((uint64_t)src[6] << 48)
        | ((uint64_t)src[7] << 56);
}

static inline float mycp_get_f32_le(const uint8_t *src) {
    uint32_t bits = mycp_get_u32_le(src);
    float f = 0.0f;
    memcpy(&f, &bits, sizeof(f));
    return f;
}

static inline bool mycp_f32_is_finite(float f) {
    uint32_t bits = 0u;
    memcpy(&bits, &f, sizeof(bits));
    return (bits & 0x7F800000u) != 0x7F800000u;
}

static inline int8_t mycp_pack_veh_throttle_brake(
    float throttle,
    float brake,
    uint16_t *inout_veh_flags
) {
    uint16_t flags = inout_veh_flags ? (*inout_veh_flags & (uint16_t)~MYCP_VEH_FLAG_REVERSE_GEAR) : 0u;
    float t = mycp_f32_is_finite(throttle) ? (throttle < -1.0f ? -1.0f : (throttle > 1.0f ? 1.0f : throttle)) : 0.0f;
    float b = mycp_f32_is_finite(brake) ? (brake < 0.0f ? 0.0f : (brake > 1.0f ? 1.0f : brake)) : 0.0f;
    int8_t out = 0;
    if (t < -0.05f && b <= 0.25f) {
        int q = (int)(t * 127.0f);
        if (q < -127) q = -127;
        if (q > -1) q = -1;
        flags |= MYCP_VEH_FLAG_REVERSE_GEAR;
        out = (int8_t)q;
    } else if (b > 0.05f) {
        int q = (int)(-b * 127.0f);
        if (q < -127) q = -127;
        if (q > -1) q = -1;
        flags |= MYCP_VEH_FLAG_BRAKE_LIGHTS;
        out = (int8_t)q;
    } else if (t > 0.05f) {
        int q = (int)(t * 127.0f);
        if (q < 1) q = 1;
        if (q > 127) q = 127;
        out = (int8_t)q;
    }
    if (inout_veh_flags) *inout_veh_flags = flags;
    return out;
}

static inline void mycp_unpack_veh_throttle_brake(
    int8_t packed,
    uint16_t veh_flags,
    float *out_throttle,
    float *out_brake
) {
    float t = 0.0f;
    float b = 0.0f;
    if (packed > 0) {
        t = (float)packed / 127.0f;
        if (t > 1.0f) t = 1.0f;
    } else if (packed < 0) {
        float mag = (float)(-(int)packed) / 127.0f;
        if (mag > 1.0f) mag = 1.0f;
        if ((veh_flags & MYCP_VEH_FLAG_REVERSE_GEAR) != 0u) {
            t = -mag;
        } else {
            b = mag;
        }
    } else if ((veh_flags & MYCP_VEH_FLAG_BRAKE_LIGHTS) != 0u) {
        b = 0.35f;
    }
    if (out_throttle) *out_throttle = t;
    if (out_brake) *out_brake = b;
}

static inline float mycp_f32_abs(float f) {
    uint32_t bits = 0u;
    float out = 0.0f;
    memcpy(&bits, &f, sizeof(bits));
    bits &= 0x7FFFFFFFu;
    memcpy(&out, &bits, sizeof(out));
    return out;
}

static inline bool mycp_is_valid_pos3(const float v[3]) {
    return mycp_f32_is_finite(v[0])
        && mycp_f32_is_finite(v[1])
        && mycp_f32_is_finite(v[2])
        && mycp_f32_abs(v[0]) < MYCP_MAX_WORLD_COORD
        && mycp_f32_abs(v[1]) < MYCP_MAX_WORLD_COORD
        && mycp_f32_abs(v[2]) < MYCP_MAX_WORLD_COORD;
}

static inline bool mycp_is_valid_vel3(const float v[3]) {
    return mycp_f32_is_finite(v[0])
        && mycp_f32_is_finite(v[1])
        && mycp_f32_is_finite(v[2])
        && mycp_f32_abs(v[0]) < MYCP_MAX_WORLD_VEL
        && mycp_f32_abs(v[1]) < MYCP_MAX_WORLD_VEL
        && mycp_f32_abs(v[2]) < MYCP_MAX_WORLD_VEL;
}

static inline int16_t mycp_quantize_angle_i16(float deg) {
    float scaled;
    if (!mycp_f32_is_finite(deg)) return 0;
    while (deg > 180.0f) deg -= 360.0f;
    while (deg < -180.0f) deg += 360.0f;
    if (deg < -180.0f) deg = -180.0f;
    if (deg > 180.0f) deg = 180.0f;
    scaled = deg * 100.0f;
    return (int16_t)(scaled >= 0.0f ? (scaled + 0.5f) : (scaled - 0.5f));
}

static inline float mycp_dequantize_angle_i16(int16_t q) {
    return (float)q * 0.01f;
}

static inline int16_t mycp_quantize_rad_i16(float rad) {
    float scaled;
    if (!mycp_f32_is_finite(rad)) return 0;
    if (rad < -3.2767f) rad = -3.2767f;
    if (rad > 3.2767f) rad = 3.2767f;
    scaled = rad * 10000.0f;
    return (int16_t)(scaled >= 0.0f ? (scaled + 0.5f) : (scaled - 0.5f));
}

static inline float mycp_dequantize_rad_i16(int16_t q) {
    return (float)q * 0.0001f;
}

static inline int16_t mycp_quantize_vel_i16(float vel_mps) {
    float scaled;
    if (!mycp_f32_is_finite(vel_mps)) return 0;
    if (vel_mps < -320.0f) vel_mps = -320.0f;
    if (vel_mps > 320.0f) vel_mps = 320.0f;
    scaled = vel_mps * 100.0f;
    return (int16_t)(scaled >= 0.0f ? (scaled + 0.5f) : (scaled - 0.5f));
}

static inline float mycp_dequantize_vel_i16(int16_t q) {
    return (float)q * 0.01f;
}

static inline int16_t mycp_quantize_rate_i16(float deg_per_s) {
    float scaled;
    if (!mycp_f32_is_finite(deg_per_s)) return 0;
    if (deg_per_s < -3276.0f) deg_per_s = -3276.0f;
    if (deg_per_s > 3276.0f) deg_per_s = 3276.0f;
    scaled = deg_per_s * 10.0f;
    return (int16_t)(scaled >= 0.0f ? (scaled + 0.5f) : (scaled - 0.5f));
}

static inline float mycp_dequantize_rate_i16(int16_t q) {
    return (float)q * 0.1f;
}

static inline void mycp_write_wire_addr(uint8_t dst[MYRL_WIRE_ADDR_SIZE], const myrl_wire_addr_t *addr) {
    dst[0] = addr->family;
    dst[1] = 0u;
    mycp_put_u16_le(dst + 2, addr->port);
    memcpy(dst + 4, addr->octets, 16u);
}

static inline bool mycp_read_wire_addr(const uint8_t src[MYRL_WIRE_ADDR_SIZE], myrl_wire_addr_t *out_addr) {
    uint8_t fam = src[0];
    if (fam != MYRL_ADDR_FAMILY_NONE && fam != MYRL_ADDR_FAMILY_V4 && fam != MYRL_ADDR_FAMILY_V6) {
        return false;
    }
    out_addr->family = fam;
    out_addr->reserved = 0u;
    out_addr->port = mycp_get_u16_le(src + 2);
    memcpy(out_addr->octets, src + 4, 16u);
    return true;
}

static inline void mycp_write_peer_endpoint(uint8_t dst[MYRL_PEER_ENDPOINT_SIZE], const myrl_peer_endpoint_t *ep) {
    uint8_t nlen = ep->name_len > MYRL_MAX_RELAY_NAME_BYTES ? (uint8_t)MYRL_MAX_RELAY_NAME_BYTES : ep->name_len;
    mycp_put_u32_le(dst, ep->peer_id);
    dst[4] = ep->platform;
    dst[5] = ep->slot;
    mycp_put_u16_le(dst + 6, ep->local_lan_port);
    mycp_write_wire_addr(dst + 8, &ep->public_addr);
    dst[28] = nlen;
    memset(dst + 29, 0, MYRL_MAX_RELAY_NAME_BYTES);
    if (nlen > 0u) memcpy(dst + 29, ep->name, nlen);
}

static inline bool mycp_read_peer_endpoint(const uint8_t src[MYRL_PEER_ENDPOINT_SIZE], myrl_peer_endpoint_t *out_ep) {
    uint8_t nlen;
    out_ep->peer_id = mycp_get_u32_le(src);
    out_ep->platform = src[4];
    out_ep->slot = src[5];
    out_ep->local_lan_port = mycp_get_u16_le(src + 6);
    if (!mycp_read_wire_addr(src + 8, &out_ep->public_addr)) return false;
    nlen = src[28];
    if (nlen > MYRL_MAX_RELAY_NAME_BYTES) nlen = (uint8_t)MYRL_MAX_RELAY_NAME_BYTES;
    out_ep->name_len = nlen;
    memset(out_ep->name, 0, MYRL_MAX_RELAY_NAME_BYTES);
    if (nlen > 0u) memcpy(out_ep->name, src + 29, nlen);
    return true;
}

/* =========================================================================
 * Room Code Helpers (Unambiguous Alphabet: ABCDEFGHJKLMNPQRSTUVWXYZ23456789)
 * ========================================================================= */

static inline bool myrl_room_char_valid(uint8_t b) {
    return (b >= 'A' && b <= 'H')
        || (b >= 'J' && b <= 'N')
        || (b >= 'P' && b <= 'Z')
        || (b >= '2' && b <= '9');
}

static inline bool myrl_room_code_is_valid_raw(const uint8_t code[6]) {
    size_t i;
    if (!code) return false;
    for (i = 0u; i < 6u; ++i) {
        if (!myrl_room_char_valid(code[i])) return false;
    }
    return true;
}

static inline bool myrl_room_code_is_zero(const uint8_t code[6]) {
    return code[0] == 0u && code[1] == 0u && code[2] == 0u
        && code[3] == 0u && code[4] == 0u && code[5] == 0u;
}

/* Parses "k7m-9p2" or "K7M9P2" into 6 validated ASCII bytes. Returns false if invalid. */
static inline bool myrl_room_code_parse(const char *input, uint8_t out_code[6]) {
    size_t len = 0u;
    const char *p;
    if (!input || !out_code) return false;
    for (p = input; *p != '\0'; ++p) {
        uint8_t c = (uint8_t)*p;
        if (c == '-' || c == ' ' || c == '\t' || c == '\r' || c == '\n') continue;
        if (c >= 'a' && c <= 'z') c = (uint8_t)(c - ('a' - 'A'));
        if (!myrl_room_char_valid(c) || len >= 6u) return false;
        out_code[len++] = c;
    }
    return len == 6u;
}

/* Formats 6 room-code bytes into NUL-terminated "XXX-XXX" (8-byte buffer). */
static inline void myrl_room_code_format(const uint8_t code[6], char out_str[8]) {
    out_str[0] = (char)code[0];
    out_str[1] = (char)code[1];
    out_str[2] = (char)code[2];
    out_str[3] = '-';
    out_str[4] = (char)code[3];
    out_str[5] = (char)code[4];
    out_str[6] = (char)code[5];
    out_str[7] = '\0';
}

/* =========================================================================
 * MYCP v3 Packet 1/2/3: PKT_HELLO / PKT_STATE / PKT_BYE (Fixed 160 Bytes)
 * ========================================================================= */

static inline void mycp_state_init(mycp_state_wire_t *pkt, uint8_t kind, uint32_t peer_id, uint8_t platform) {
    memset(pkt, 0, sizeof(*pkt));
    pkt->magic[0] = MYCP_MAGIC_0;
    pkt->magic[1] = MYCP_MAGIC_1;
    pkt->magic[2] = MYCP_MAGIC_2;
    pkt->magic[3] = MYCP_MAGIC_3;
    pkt->version = MYCP_PROTO_VER;
    pkt->kind = kind;
    pkt->peer_id = peer_id;
    pkt->weather_id = -1;
    pkt->hour = 12u;
    pkt->seat_idx = -1;
    pkt->health_pct = 100u;
    pkt->platform = platform;
}

static inline uint8_t mycp_door_mask_from_veh_flags(uint16_t veh_flags) {
    return (uint8_t)(((veh_flags & (uint16_t)MYCP_VEH_FLAG_DOORS_MASK) >> 8u) & (uint16_t)MYCP_DOOR_MASK_ALL);
}

static inline uint16_t mycp_apply_door_mask_to_veh_flags(uint16_t veh_flags, uint8_t door_mask) {
    return (uint16_t)((veh_flags & (uint16_t)~MYCP_VEH_FLAG_DOORS_MASK)
        | (((uint16_t)(door_mask & (uint8_t)MYCP_DOOR_MASK_ALL)) << 8u));
}

static inline size_t mycp_state_encode(const mycp_state_wire_t *pkt, uint8_t out_buf[MYCP_STATE_PACKET_SIZE]) {
    size_t i;
    int8_t seat;
    uint8_t eff_door_mask;
    uint16_t eff_veh_flags;
    memset(out_buf, 0, MYCP_STATE_PACKET_SIZE);
    out_buf[0] = MYCP_MAGIC_0;
    out_buf[1] = MYCP_MAGIC_1;
    out_buf[2] = MYCP_MAGIC_2;
    out_buf[3] = MYCP_MAGIC_3;
    out_buf[4] = MYCP_PROTO_VER;
    out_buf[5] = pkt->kind;
    mycp_put_u16_le(out_buf + 6, pkt->flags);
    mycp_put_u32_le(out_buf + 8, pkt->peer_id);
    memcpy(out_buf + 12, pkt->name, 12u);
    mycp_put_u64_le(out_buf + 24, pkt->ped_model);
    for (i = 0u; i < 3u; ++i) {
        mycp_put_f32_le(out_buf + 32u + i * 4u, pkt->pos[i]);
        mycp_put_f32_le(out_buf + 44u + i * 4u, pkt->vel[i]);
        mycp_put_f32_le(out_buf + 68u + i * 4u, pkt->veh_pos[i]);
    }
    mycp_put_f32_le(out_buf + 56, pkt->heading_deg);
    mycp_put_u64_le(out_buf + 60, pkt->veh_model);
    mycp_put_f32_le(out_buf + 80, pkt->veh_heading_deg);
    mycp_put_u32_le(out_buf + 84, pkt->weapon_hash);
    mycp_put_u32_le(out_buf + 88, (uint32_t)pkt->weather_id);
    out_buf[92] = pkt->hour > 23u ? 23u : pkt->hour;
    out_buf[93] = pkt->minute > 59u ? 59u : pkt->minute;
    mycp_put_u16_le(out_buf + 94, pkt->seq);
    mycp_put_u16_le(out_buf + 96, (uint16_t)pkt->veh_pitch_q);
    mycp_put_u16_le(out_buf + 98, (uint16_t)pkt->veh_roll_q);
    memcpy(out_buf + 100, pkt->veh_rgb, 3u);
    seat = pkt->seat_idx;
    if (seat < -1) seat = -1;
    if (seat > 7) seat = 7;
    out_buf[103] = (uint8_t)seat;
    mycp_put_u32_le(out_buf + 104, pkt->ride_host_peer_id);
    mycp_put_u16_le(out_buf + 108, pkt->action_flags);
    out_buf[110] = pkt->health_pct > 100u ? 100u : pkt->health_pct;
    out_buf[111] = pkt->has_veh_rgb ? 1u : 0u;
    for (i = 0u; i < 3u; ++i) {
        mycp_put_f32_le(out_buf + 112u + i * 4u, pkt->aim_pos[i]);
    }
    mycp_put_u32_le(out_buf + 124, pkt->tx_stamp_ms);
    /* v3 extension block */
    out_buf[128] = pkt->platform;
    out_buf[129] = pkt->stance > MYCP_STANCE_PRONE ? (uint8_t)MYCP_STANCE_PRONE : pkt->stance;
    mycp_put_u16_le(out_buf + 130, (uint16_t)pkt->veh_steer_rad_q);
    out_buf[132] = (uint8_t)pkt->veh_throttle_brake;
    out_buf[133] = pkt->protag_slot > 2u ? 2u : pkt->protag_slot;
    eff_door_mask = (uint8_t)((pkt->door_mask & (uint8_t)MYCP_DOOR_MASK_ALL)
        | mycp_door_mask_from_veh_flags(pkt->veh_flags));
    eff_veh_flags = mycp_apply_door_mask_to_veh_flags(pkt->veh_flags, eff_door_mask);
    mycp_put_u16_le(out_buf + 134, eff_veh_flags);
    out_buf[136] = pkt->armor_pct > 100u ? 100u : pkt->armor_pct;
    out_buf[137] = pkt->wanted_level > 5u ? 5u : pkt->wanted_level;
    mycp_put_u16_le(out_buf + 138, pkt->state_bag_rev);
    mycp_put_u32_le(out_buf + 140, pkt->walk_arch_hash);
    memcpy(out_buf + 144, pkt->room_code, 6u);
    mycp_put_u16_le(out_buf + 150, (uint16_t)pkt->veh_yaw_rate_q);
    for (i = 0u; i < 3u; ++i) {
        mycp_put_u16_le(out_buf + 152u + i * 2u, (uint16_t)pkt->ragdoll_vel_q[i]);
    }
    out_buf[158] = eff_door_mask;
    out_buf[159] = pkt->tire_burst_mask;
    return MYCP_STATE_PACKET_SIZE;
}

static inline bool mycp_state_decode(const uint8_t *buf, size_t len, mycp_state_wire_t *out_pkt) {
    size_t i;
    int8_t seat;
    if (!buf || !out_pkt || len < MYCP_STATE_PACKET_SIZE || len > MYCP_MAX_UDP_PAYLOAD) {
        return false;
    }
    if (buf[0] != MYCP_MAGIC_0 || buf[1] != MYCP_MAGIC_1 || buf[2] != MYCP_MAGIC_2 || buf[3] != MYCP_MAGIC_3) {
        return false;
    }
    if (buf[4] != MYCP_PROTO_VER) return false;
    if (buf[5] != MYCP_PKT_HELLO && buf[5] != MYCP_PKT_STATE && buf[5] != MYCP_PKT_BYE) {
        return false;
    }
    memset(out_pkt, 0, sizeof(*out_pkt));
    memcpy(out_pkt->magic, buf, 4u);
    out_pkt->version = buf[4];
    out_pkt->kind = buf[5];
    out_pkt->flags = mycp_get_u16_le(buf + 6);
    out_pkt->peer_id = mycp_get_u32_le(buf + 8);
    memcpy(out_pkt->name, buf + 12, 12u);
    out_pkt->ped_model = mycp_get_u64_le(buf + 24);
    for (i = 0u; i < 3u; ++i) {
        out_pkt->pos[i] = mycp_get_f32_le(buf + 32u + i * 4u);
        out_pkt->vel[i] = mycp_get_f32_le(buf + 44u + i * 4u);
        out_pkt->veh_pos[i] = mycp_get_f32_le(buf + 68u + i * 4u);
    }
    out_pkt->heading_deg = mycp_get_f32_le(buf + 56);
    out_pkt->veh_model = mycp_get_u64_le(buf + 60);
    out_pkt->veh_heading_deg = mycp_get_f32_le(buf + 80);
    out_pkt->weapon_hash = mycp_get_u32_le(buf + 84);
    out_pkt->weather_id = (int32_t)mycp_get_u32_le(buf + 88);
    out_pkt->hour = buf[92] > 23u ? 23u : buf[92];
    out_pkt->minute = buf[93] > 59u ? 59u : buf[93];
    out_pkt->seq = mycp_get_u16_le(buf + 94);
    out_pkt->veh_pitch_q = (int16_t)mycp_get_u16_le(buf + 96);
    out_pkt->veh_roll_q = (int16_t)mycp_get_u16_le(buf + 98);
    memcpy(out_pkt->veh_rgb, buf + 100, 3u);
    seat = (int8_t)buf[103];
    if (seat < -1) seat = -1;
    if (seat > 7) seat = 7;
    out_pkt->seat_idx = seat;
    out_pkt->ride_host_peer_id = mycp_get_u32_le(buf + 104);
    out_pkt->action_flags = mycp_get_u16_le(buf + 108);
    out_pkt->health_pct = buf[110] > 100u ? 100u : buf[110];
    out_pkt->has_veh_rgb = buf[111] ? 1u : 0u;
    for (i = 0u; i < 3u; ++i) {
        out_pkt->aim_pos[i] = mycp_get_f32_le(buf + 112u + i * 4u);
    }
    out_pkt->tx_stamp_ms = mycp_get_u32_le(buf + 124);
    out_pkt->platform = buf[128] <= MYCP_PLATFORM_LINUX_PROTON ? buf[128] : (uint8_t)MYCP_PLATFORM_UNKNOWN;
    out_pkt->stance = buf[129] > MYCP_STANCE_PRONE ? (uint8_t)MYCP_STANCE_PRONE : buf[129];
    out_pkt->veh_steer_rad_q = (int16_t)mycp_get_u16_le(buf + 130);
    out_pkt->veh_throttle_brake = (int8_t)buf[132];
    out_pkt->protag_slot = buf[133] > 2u ? 2u : buf[133];
    out_pkt->veh_flags = mycp_get_u16_le(buf + 134);
    out_pkt->armor_pct = buf[136] > 100u ? 100u : buf[136];
    out_pkt->wanted_level = buf[137] > 5u ? 5u : buf[137];
    out_pkt->state_bag_rev = mycp_get_u16_le(buf + 138);
    out_pkt->walk_arch_hash = mycp_get_u32_le(buf + 140);
    memcpy(out_pkt->room_code, buf + 144, 6u);
    out_pkt->veh_yaw_rate_q = (int16_t)mycp_get_u16_le(buf + 150);
    for (i = 0u; i < 3u; ++i) {
        out_pkt->ragdoll_vel_q[i] = (int16_t)mycp_get_u16_le(buf + 152u + i * 2u);
    }
    out_pkt->door_mask = (uint8_t)((buf[158] & (uint8_t)MYCP_DOOR_MASK_ALL)
        | mycp_door_mask_from_veh_flags(out_pkt->veh_flags));
    out_pkt->veh_flags = mycp_apply_door_mask_to_veh_flags(out_pkt->veh_flags, out_pkt->door_mask);
    out_pkt->tire_burst_mask = buf[159];

    if (!myrl_room_code_is_zero(out_pkt->room_code) && !myrl_room_code_is_valid_raw(out_pkt->room_code)) {
        return false;
    }
    if (!mycp_is_valid_pos3(out_pkt->pos)
        || !mycp_is_valid_vel3(out_pkt->vel)
        || !mycp_f32_is_finite(out_pkt->heading_deg)
        || !mycp_is_valid_pos3(out_pkt->veh_pos)
        || !mycp_f32_is_finite(out_pkt->veh_heading_deg)
        || !mycp_is_valid_pos3(out_pkt->aim_pos)) {
        return false;
    }
    return true;
}

/* =========================================================================
 * MYCP v3 Packet 4: PKT_EVENT (All 7 Sub-Kinds)
 * ========================================================================= */

static inline size_t mycp_event_encode(const mycp_event_t *evt, uint8_t *out_buf, size_t out_cap) {
    size_t plen = 0u;
    size_t i;
    if (!evt || !out_buf || out_cap < 12u) return 0u;
    out_buf[0] = MYCP_MAGIC_0;
    out_buf[1] = MYCP_MAGIC_1;
    out_buf[2] = MYCP_MAGIC_2;
    out_buf[3] = MYCP_MAGIC_3;
    out_buf[4] = MYCP_PROTO_VER;
    out_buf[5] = MYCP_PKT_EVENT;
    out_buf[6] = evt->evt_kind;
    mycp_put_u32_le(out_buf + 8, evt->peer_id);

    switch (evt->evt_kind) {
    case MYCP_EVT_WEAPON_SHOT:
        plen = 28u;
        if (out_cap < 12u + plen) return 0u;
        for (i = 0u; i < 3u; ++i) {
            mycp_put_f32_le(out_buf + 12u + i * 4u, evt->data.weapon_shot.start[i]);
            mycp_put_f32_le(out_buf + 24u + i * 4u, evt->data.weapon_shot.end[i]);
        }
        mycp_put_u32_le(out_buf + 36, evt->data.weapon_shot.weapon_hash);
        break;
    case MYCP_EVT_EXPLOSION:
        plen = 16u;
        if (out_cap < 12u + plen) return 0u;
        for (i = 0u; i < 3u; ++i) {
            mycp_put_f32_le(out_buf + 12u + i * 4u, evt->data.explosion.pos[i]);
        }
        mycp_put_u32_le(out_buf + 24, evt->data.explosion.tag);
        break;
    case MYCP_EVT_QUICK_CHAT: {
        size_t slen = evt->data.quick_chat.sender_len;
        size_t tlen = evt->data.quick_chat.text_len;
        if (slen > MYCP_EVT_QCHAT_MAX_SENDER) slen = MYCP_EVT_QCHAT_MAX_SENDER;
        if (tlen > MYCP_EVT_QCHAT_MAX_TEXT) tlen = MYCP_EVT_QCHAT_MAX_TEXT;
        if (tlen == 0u) return 0u;
        plen = 1u + slen + tlen;
        if (out_cap < 12u + plen) return 0u;
        out_buf[12] = (uint8_t)slen;
        if (slen > 0u) memcpy(out_buf + 13, evt->data.quick_chat.sender, slen);
        memcpy(out_buf + 13u + slen, evt->data.quick_chat.text, tlen);
        break;
    }
    case MYCP_EVT_TELEPORT_INVITE:
        plen = 12u;
        if (out_cap < 12u + plen) return 0u;
        for (i = 0u; i < 3u; ++i) {
            mycp_put_f32_le(out_buf + 12u + i * 4u, evt->data.teleport_invite.pos[i]);
        }
        break;
    case MYCP_EVT_DAMAGE_HIT:
        plen = 15u;
        if (out_cap < 12u + plen) return 0u;
        mycp_put_u32_le(out_buf + 12, evt->data.damage_hit.target_peer_id);
        mycp_put_f32_le(out_buf + 16, evt->data.damage_hit.damage);
        mycp_put_u32_le(out_buf + 20, evt->data.damage_hit.weapon_hash);
        mycp_put_u16_le(out_buf + 24, evt->data.damage_hit.bone_tag);
        out_buf[26] = evt->data.damage_hit.lethal ? 1u : 0u;
        break;
    case MYCP_EVT_EMOTE_TRIGGER:
        plen = 2u;
        if (out_cap < 12u + plen) return 0u;
        mycp_put_u16_le(out_buf + 12, evt->data.emote_trigger.anim_id);
        break;
    case MYCP_EVT_SUMMON_ALL:
        plen = 12u;
        if (out_cap < 12u + plen) return 0u;
        for (i = 0u; i < 3u; ++i) {
            mycp_put_f32_le(out_buf + 12u + i * 4u, evt->data.summon_all.pos[i]);
        }
        break;
    case MYCP_EVT_WORLD_NPC_DAMAGE: {
        float dmg = evt->data.world_npc_damage.damage;
        if (!mycp_f32_is_finite(dmg) || dmg < 0.0f) dmg = 0.0f;
        if (dmg > 10000.0f) dmg = 10000.0f;
        plen = 13u;
        if (out_cap < 12u + plen) return 0u;
        mycp_put_u32_le(out_buf + 12, evt->data.world_npc_damage.net_ent_id);
        mycp_put_f32_le(out_buf + 16, dmg);
        mycp_put_u32_le(out_buf + 20, evt->data.world_npc_damage.weapon_hash);
        out_buf[24] = evt->data.world_npc_damage.lethal ? 1u : 0u;
        break;
    }
    case MYCP_EVT_WORLD_NPC_COMBAT_STATE: {
        uint8_t hp = evt->data.world_npc_combat_state.health_pct;
        if (hp > 100u) hp = 100u;
        plen = 10u;
        if (out_cap < 12u + plen) return 0u;
        mycp_put_u32_le(out_buf + 12, evt->data.world_npc_combat_state.net_ent_id);
        mycp_put_u32_le(out_buf + 16, evt->data.world_npc_combat_state.weapon_hash);
        out_buf[20] = hp;
        out_buf[21] = evt->data.world_npc_combat_state.flags;
        break;
    }
    case MYCP_EVT_CUTSCENE_START: {
        float yaw = mycp_f32_is_finite(evt->data.cutscene_start.yaw_deg)
            ? evt->data.cutscene_start.yaw_deg
            : 0.0f;
        plen = 28u;
        if (out_cap < 12u + plen) return 0u;
        mycp_put_u32_le(out_buf + 12, evt->data.cutscene_start.scene_hash);
        mycp_put_u32_le(out_buf + 16, evt->data.cutscene_start.playback_list_hash);
        mycp_put_u32_le(out_buf + 20, evt->data.cutscene_start.time_ms);
        mycp_put_f32_le(out_buf + 24, evt->data.cutscene_start.origin[0]);
        mycp_put_f32_le(out_buf + 28, evt->data.cutscene_start.origin[1]);
        mycp_put_f32_le(out_buf + 32, evt->data.cutscene_start.origin[2]);
        mycp_put_f32_le(out_buf + 36, yaw);
        break;
    }
    case MYCP_EVT_CUTSCENE_SYNC:
        plen = 8u;
        if (out_cap < 12u + plen) return 0u;
        mycp_put_u32_le(out_buf + 12, evt->data.cutscene_sync.scene_hash);
        mycp_put_u32_le(out_buf + 16, evt->data.cutscene_sync.time_ms);
        break;
    case MYCP_EVT_CUTSCENE_END:
        plen = 4u;
        if (out_cap < 12u + plen) return 0u;
        mycp_put_u32_le(out_buf + 12, evt->data.cutscene_end.scene_hash);
        break;
    case MYCP_EVT_VEH_RADIO:
        plen = 8u;
        if (out_cap < 12u + plen) return 0u;
        mycp_put_u32_le(out_buf + 12, evt->data.veh_radio.station_hash);
        mycp_put_u32_le(out_buf + 16, evt->data.veh_radio.veh_net_id);
        break;
    case MYCP_EVT_GUNSHOT: {
        float dmg = evt->data.gunshot.damage;
        if (!mycp_f32_is_finite(dmg) || dmg < 0.0f) dmg = 0.0f;
        if (dmg > 10000.0f) dmg = 10000.0f;
        plen = 32u;
        if (out_cap < 12u + plen) return 0u;
        for (i = 0u; i < 3u; ++i) {
            mycp_put_f32_le(out_buf + 12u + i * 4u, evt->data.gunshot.origin[i]);
            mycp_put_f32_le(out_buf + 24u + i * 4u, evt->data.gunshot.target[i]);
        }
        mycp_put_u32_le(out_buf + 36, evt->data.gunshot.weapon_hash);
        mycp_put_f32_le(out_buf + 40, dmg);
        break;
    }
    case MYCP_EVT_EXPLOSION_EX: {
        int32_t etag = evt->data.explosion_ex.explosion_tag;
        float sc = evt->data.explosion_ex.dmg_scale;
        if (etag < -1) etag = -1;
        if (etag > 255) etag = 255;
        if (!mycp_f32_is_finite(sc)) sc = 1.0f;
        if (sc < 0.0f) sc = 0.0f;
        if (sc > 10.0f) sc = 10.0f;
        plen = 20u;
        if (out_cap < 12u + plen) return 0u;
        for (i = 0u; i < 3u; ++i) {
            mycp_put_f32_le(out_buf + 12u + i * 4u, evt->data.explosion_ex.pos[i]);
        }
        mycp_put_u32_le(out_buf + 24, (uint32_t)etag);
        mycp_put_f32_le(out_buf + 28, sc);
        break;
    }
    case MYCP_EVT_MISSION_OBJECTIVE:
        plen = 28u;
        if (out_cap < 12u + plen) return 0u;
        out_buf[12] = evt->data.mission_objective.mission_active ? 1u : 0u;
        out_buf[13] = 0u;
        out_buf[14] = 0u;
        out_buf[15] = 0u;
        mycp_put_u32_le(out_buf + 16, evt->data.mission_objective.mission_hash);
        for (i = 0u; i < 3u; ++i) {
            mycp_put_f32_le(out_buf + 20u + i * 4u, evt->data.mission_objective.objective_pos[i]);
        }
        mycp_put_u32_le(out_buf + 32, evt->data.mission_objective.blip_sprite);
        mycp_put_u32_le(out_buf + 36, evt->data.mission_objective.blip_color);
        break;
    default:
        return 0u;
    }
    out_buf[7] = (uint8_t)plen;
    return 12u + plen;
}

static inline bool mycp_event_decode(const uint8_t *buf, size_t len, mycp_event_t *out_evt) {
    size_t plen;
    size_t i;
    if (!buf || !out_evt || len < 12u || len > MYCP_MAX_UDP_PAYLOAD) return false;
    if (buf[0] != MYCP_MAGIC_0 || buf[1] != MYCP_MAGIC_1 || buf[2] != MYCP_MAGIC_2 || buf[3] != MYCP_MAGIC_3) {
        return false;
    }
    if (buf[4] != MYCP_PROTO_VER || buf[5] != MYCP_PKT_EVENT) return false;
    plen = (size_t)buf[7];
    if (len < 12u + plen) return false;

    memset(out_evt, 0, sizeof(*out_evt));
    out_evt->evt_kind = buf[6];
    out_evt->peer_id = mycp_get_u32_le(buf + 8);

    switch (out_evt->evt_kind) {
    case MYCP_EVT_WEAPON_SHOT:
        if (plen < 28u) return false;
        for (i = 0u; i < 3u; ++i) {
            out_evt->data.weapon_shot.start[i] = mycp_get_f32_le(buf + 12u + i * 4u);
            out_evt->data.weapon_shot.end[i] = mycp_get_f32_le(buf + 24u + i * 4u);
        }
        out_evt->data.weapon_shot.weapon_hash = mycp_get_u32_le(buf + 36);
        return mycp_is_valid_pos3(out_evt->data.weapon_shot.start)
            && mycp_is_valid_pos3(out_evt->data.weapon_shot.end);
    case MYCP_EVT_EXPLOSION:
        if (plen < 16u) return false;
        for (i = 0u; i < 3u; ++i) {
            out_evt->data.explosion.pos[i] = mycp_get_f32_le(buf + 12u + i * 4u);
        }
        out_evt->data.explosion.tag = mycp_get_u32_le(buf + 24);
        return mycp_is_valid_pos3(out_evt->data.explosion.pos);
    case MYCP_EVT_QUICK_CHAT: {
        size_t slen;
        size_t tlen;
        if (plen < 2u) return false;
        slen = (size_t)buf[12];
        if (slen > MYCP_EVT_QCHAT_MAX_SENDER) slen = MYCP_EVT_QCHAT_MAX_SENDER;
        if (1u + slen >= plen) return false;
        tlen = plen - 1u - slen;
        if (tlen > MYCP_EVT_QCHAT_MAX_TEXT) tlen = MYCP_EVT_QCHAT_MAX_TEXT;
        if (tlen == 0u) return false;
        out_evt->data.quick_chat.sender_len = (uint8_t)slen;
        out_evt->data.quick_chat.text_len = (uint8_t)tlen;
        if (slen > 0u) memcpy(out_evt->data.quick_chat.sender, buf + 13, slen);
        out_evt->data.quick_chat.sender[slen] = '\0';
        memcpy(out_evt->data.quick_chat.text, buf + 13u + slen, tlen);
        out_evt->data.quick_chat.text[tlen] = '\0';
        return true;
    }
    case MYCP_EVT_TELEPORT_INVITE:
        if (plen < 12u) return false;
        for (i = 0u; i < 3u; ++i) {
            out_evt->data.teleport_invite.pos[i] = mycp_get_f32_le(buf + 12u + i * 4u);
        }
        return mycp_is_valid_pos3(out_evt->data.teleport_invite.pos);
    case MYCP_EVT_DAMAGE_HIT:
        if (plen < 15u) return false;
        out_evt->data.damage_hit.target_peer_id = mycp_get_u32_le(buf + 12);
        out_evt->data.damage_hit.damage = mycp_get_f32_le(buf + 16);
        out_evt->data.damage_hit.weapon_hash = mycp_get_u32_le(buf + 20);
        out_evt->data.damage_hit.bone_tag = mycp_get_u16_le(buf + 24);
        out_evt->data.damage_hit.lethal = (buf[26] != 0u);
        return mycp_f32_is_finite(out_evt->data.damage_hit.damage)
            && out_evt->data.damage_hit.damage >= 0.0f
            && out_evt->data.damage_hit.damage <= 10000.0f;
    case MYCP_EVT_EMOTE_TRIGGER:
        if (plen < 2u) return false;
        out_evt->data.emote_trigger.anim_id = mycp_get_u16_le(buf + 12);
        return true;
    case MYCP_EVT_SUMMON_ALL:
        if (plen < 12u) return false;
        for (i = 0u; i < 3u; ++i) {
            out_evt->data.summon_all.pos[i] = mycp_get_f32_le(buf + 12u + i * 4u);
        }
        return mycp_is_valid_pos3(out_evt->data.summon_all.pos);
    case MYCP_EVT_WORLD_NPC_DAMAGE:
        if (plen < 13u) return false;
        out_evt->data.world_npc_damage.net_ent_id = mycp_get_u32_le(buf + 12);
        out_evt->data.world_npc_damage.damage = mycp_get_f32_le(buf + 16);
        out_evt->data.world_npc_damage.weapon_hash = mycp_get_u32_le(buf + 20);
        out_evt->data.world_npc_damage.lethal = (buf[24] != 0u);
        return out_evt->data.world_npc_damage.net_ent_id != 0u
            && mycp_f32_is_finite(out_evt->data.world_npc_damage.damage)
            && out_evt->data.world_npc_damage.damage >= 0.0f
            && out_evt->data.world_npc_damage.damage <= 10000.0f;
    case MYCP_EVT_WORLD_NPC_COMBAT_STATE: {
        uint8_t hp;
        if (plen < 10u) return false;
        out_evt->data.world_npc_combat_state.net_ent_id = mycp_get_u32_le(buf + 12);
        out_evt->data.world_npc_combat_state.weapon_hash = mycp_get_u32_le(buf + 16);
        hp = buf[20];
        out_evt->data.world_npc_combat_state.health_pct = hp > 100u ? 100u : hp;
        out_evt->data.world_npc_combat_state.flags = buf[21];
        return out_evt->data.world_npc_combat_state.net_ent_id != 0u;
    }
    case MYCP_EVT_CUTSCENE_START:
        if (plen < 28u) return false;
        out_evt->data.cutscene_start.scene_hash = mycp_get_u32_le(buf + 12);
        out_evt->data.cutscene_start.playback_list_hash = mycp_get_u32_le(buf + 16);
        out_evt->data.cutscene_start.time_ms = mycp_get_u32_le(buf + 20);
        out_evt->data.cutscene_start.origin[0] = mycp_get_f32_le(buf + 24);
        out_evt->data.cutscene_start.origin[1] = mycp_get_f32_le(buf + 28);
        out_evt->data.cutscene_start.origin[2] = mycp_get_f32_le(buf + 32);
        out_evt->data.cutscene_start.yaw_deg = mycp_get_f32_le(buf + 36);
        return out_evt->data.cutscene_start.scene_hash != 0u
            && mycp_is_valid_pos3(out_evt->data.cutscene_start.origin)
            && mycp_f32_is_finite(out_evt->data.cutscene_start.yaw_deg);
    case MYCP_EVT_CUTSCENE_SYNC:
        if (plen < 8u) return false;
        out_evt->data.cutscene_sync.scene_hash = mycp_get_u32_le(buf + 12);
        out_evt->data.cutscene_sync.time_ms = mycp_get_u32_le(buf + 16);
        return out_evt->data.cutscene_sync.scene_hash != 0u;
    case MYCP_EVT_CUTSCENE_END:
        if (plen < 4u) return false;
        out_evt->data.cutscene_end.scene_hash = mycp_get_u32_le(buf + 12);
        return out_evt->data.cutscene_end.scene_hash != 0u;
    case MYCP_EVT_VEH_RADIO:
        if (plen < 8u) return false;
        out_evt->data.veh_radio.station_hash = mycp_get_u32_le(buf + 12);
        out_evt->data.veh_radio.veh_net_id = mycp_get_u32_le(buf + 16);
        return true;
    case MYCP_EVT_GUNSHOT:
        if (plen < 32u) return false;
        for (i = 0u; i < 3u; ++i) {
            out_evt->data.gunshot.origin[i] = mycp_get_f32_le(buf + 12u + i * 4u);
            out_evt->data.gunshot.target[i] = mycp_get_f32_le(buf + 24u + i * 4u);
        }
        out_evt->data.gunshot.weapon_hash = mycp_get_u32_le(buf + 36);
        out_evt->data.gunshot.damage = mycp_get_f32_le(buf + 40);
        return mycp_is_valid_pos3(out_evt->data.gunshot.origin)
            && mycp_is_valid_pos3(out_evt->data.gunshot.target)
            && mycp_f32_is_finite(out_evt->data.gunshot.damage)
            && out_evt->data.gunshot.damage >= 0.0f
            && out_evt->data.gunshot.damage <= 10000.0f;
    case MYCP_EVT_EXPLOSION_EX:
        if (plen < 20u) return false;
        for (i = 0u; i < 3u; ++i) {
            out_evt->data.explosion_ex.pos[i] = mycp_get_f32_le(buf + 12u + i * 4u);
        }
        out_evt->data.explosion_ex.explosion_tag = (int32_t)mycp_get_u32_le(buf + 24);
        out_evt->data.explosion_ex.dmg_scale = mycp_get_f32_le(buf + 28);
        return mycp_is_valid_pos3(out_evt->data.explosion_ex.pos)
            && out_evt->data.explosion_ex.explosion_tag >= -1
            && out_evt->data.explosion_ex.explosion_tag <= 255
            && mycp_f32_is_finite(out_evt->data.explosion_ex.dmg_scale)
            && out_evt->data.explosion_ex.dmg_scale >= 0.0f
            && out_evt->data.explosion_ex.dmg_scale <= 10.0f;
    case MYCP_EVT_MISSION_OBJECTIVE:
        if (plen < 28u) return false;
        out_evt->data.mission_objective.mission_active = (buf[12] != 0u);
        out_evt->data.mission_objective.mission_hash = mycp_get_u32_le(buf + 16);
        for (i = 0u; i < 3u; ++i) {
            out_evt->data.mission_objective.objective_pos[i] = mycp_get_f32_le(buf + 20u + i * 4u);
        }
        out_evt->data.mission_objective.blip_sprite = mycp_get_u32_le(buf + 32);
        out_evt->data.mission_objective.blip_color = mycp_get_u32_le(buf + 36);
        return mycp_is_valid_pos3(out_evt->data.mission_objective.objective_pos);
    default:
        return false;
    }
}

/* =========================================================================
 * MYCP v3 Packet 5: PKT_WORLD_SYNC (<= 12 Vehs + <= 32 Peds, <= 36 Total)
 * ========================================================================= */

/* Priority score for Host PKT_WORLD_SYNC NPC selection (<= 100 m), 1:1 parity with Rust. */
static inline int32_t mycp_score_world_sync_ped_priority(
    float dist_m,
    uint8_t flags,
    uint32_t weapon_hash,
    uint8_t health_pct
) {
    int32_t score;
    bool is_dead;
    if (!mycp_f32_is_finite(dist_m) || dist_m < 0.0f || dist_m > MYCP_WORLD_SYNC_MAX_DIST_M) {
        return -1000000;
    }
    score = (int32_t)((MYCP_WORLD_SYNC_MAX_DIST_M - dist_m) * 10.0f);
    is_dead = ((flags & MYCP_WS_PED_FLAG_DEAD) != 0u) || (health_pct == 0u);
    if (!is_dead) {
        if ((flags & MYCP_WS_PED_FLAG_MISSION) != 0u) score += 10000;
        if ((flags & MYCP_WS_PED_FLAG_HOSTILE) != 0u) score += 6000;
        if ((flags & MYCP_WS_PED_FLAG_IN_COMBAT) != 0u) score += 5000;
        if (((flags & MYCP_WS_PED_FLAG_ARMED) != 0u) || (weapon_hash != 0u)) score += 3000;
    } else if ((flags & MYCP_WS_PED_FLAG_MISSION) != 0u) {
        score += 1500;
    } else if ((flags & (MYCP_WS_PED_FLAG_HOSTILE | MYCP_WS_PED_FLAG_IN_COMBAT)) != 0u) {
        score += 400;
    } else {
        score -= 2000;
    }
    return score;
}

static inline size_t mycp_world_sync_encode(
    uint32_t host_peer_id,
    const mycp_world_entry_wire_t *vehs,
    size_t veh_count,
    const mycp_world_entry_wire_t *peds,
    size_t ped_count,
    uint8_t *out_buf,
    size_t out_cap
) {
    size_t vc = veh_count > MYCP_WORLD_SYNC_MAX_PER_PACKET ? MYCP_WORLD_SYNC_MAX_PER_PACKET : veh_count;
    size_t max_pc = MYCP_WORLD_SYNC_MAX_PER_PACKET - vc;
    size_t pc = ped_count > max_pc ? max_pc : ped_count;
    size_t total;
    size_t i;
    size_t off;
    total = vc + pc;
    if (!out_buf || out_cap < 12u + total * MYCP_WORLD_ENTRY_SIZE) return 0u;
    if (vc > 0u && !vehs) return 0u;
    if (pc > 0u && !peds) return 0u;

    out_buf[0] = MYCP_MAGIC_0;
    out_buf[1] = MYCP_MAGIC_1;
    out_buf[2] = MYCP_MAGIC_2;
    out_buf[3] = MYCP_MAGIC_3;
    out_buf[4] = MYCP_PROTO_VER;
    out_buf[5] = MYCP_PKT_WORLD_SYNC;
    out_buf[6] = (uint8_t)vc;
    out_buf[7] = (uint8_t)pc;
    mycp_put_u32_le(out_buf + 8, host_peer_id);

    off = 12u;
    for (i = 0u; i < total; ++i) {
        const mycp_world_entry_wire_t *e = (i < vc) ? &vehs[i] : &peds[i - vc];
        mycp_put_u32_le(out_buf + off, e->net_id);
        mycp_put_u64_le(out_buf + off + 4u, e->model_hash);
        mycp_put_f32_le(out_buf + off + 12u, e->pos[0]);
        mycp_put_f32_le(out_buf + off + 16u, e->pos[1]);
        mycp_put_f32_le(out_buf + off + 20u, e->pos[2]);
        mycp_put_u16_le(out_buf + off + 24u, (uint16_t)e->heading_q);
        mycp_put_u16_le(out_buf + off + 26u, (uint16_t)e->vel_q[0]);
        mycp_put_u16_le(out_buf + off + 28u, (uint16_t)e->vel_q[1]);
        mycp_put_u16_le(out_buf + off + 30u, (uint16_t)e->vel_q[2]);
        off += MYCP_WORLD_ENTRY_SIZE;
    }
    return off;
}

static inline bool mycp_world_sync_decode(
    const uint8_t *buf,
    size_t len,
    uint32_t *out_host_peer_id,
    mycp_world_entry_wire_t *out_vehs,
    size_t max_vehs,
    size_t *out_veh_count,
    mycp_world_entry_wire_t *out_peds,
    size_t max_peds,
    size_t *out_ped_count
) {
    size_t vc;
    size_t pc;
    size_t total;
    size_t i;
    size_t wv = 0u;
    size_t wp = 0u;
    if (!buf || !out_host_peer_id || !out_veh_count || !out_ped_count) return false;
    if (len < 12u || len > MYCP_MAX_UDP_PAYLOAD) return false;
    if (buf[0] != MYCP_MAGIC_0 || buf[1] != MYCP_MAGIC_1 || buf[2] != MYCP_MAGIC_2 || buf[3] != MYCP_MAGIC_3) {
        return false;
    }
    if (buf[4] != MYCP_PROTO_VER || buf[5] != MYCP_PKT_WORLD_SYNC) return false;

    vc = (size_t)buf[6];
    if (vc > MYCP_WORLD_SYNC_MAX_PER_PACKET) vc = MYCP_WORLD_SYNC_MAX_PER_PACKET;
    pc = (size_t)buf[7];
    if (pc > MYCP_WORLD_SYNC_MAX_PER_PACKET - vc) pc = MYCP_WORLD_SYNC_MAX_PER_PACKET - vc;
    total = vc + pc;
    if (len < 12u + total * MYCP_WORLD_ENTRY_SIZE) return false;

    *out_host_peer_id = mycp_get_u32_le(buf + 8);
    for (i = 0u; i < total; ++i) {
        size_t off = 12u + i * MYCP_WORLD_ENTRY_SIZE;
        mycp_world_entry_wire_t e;
        e.net_id = mycp_get_u32_le(buf + off);
        e.model_hash = mycp_get_u64_le(buf + off + 4u);
        e.pos[0] = mycp_get_f32_le(buf + off + 12u);
        e.pos[1] = mycp_get_f32_le(buf + off + 16u);
        e.pos[2] = mycp_get_f32_le(buf + off + 20u);
        e.heading_q = (int16_t)mycp_get_u16_le(buf + off + 24u);
        e.vel_q[0] = (int16_t)mycp_get_u16_le(buf + off + 26u);
        e.vel_q[1] = (int16_t)mycp_get_u16_le(buf + off + 28u);
        e.vel_q[2] = (int16_t)mycp_get_u16_le(buf + off + 30u);
        if (!mycp_is_valid_pos3(e.pos) || e.model_hash == 0u) continue;
        if (i < vc) {
            if (out_vehs && wv < max_vehs) out_vehs[wv++] = e;
        } else {
            if (out_peds && wp < max_peds) out_peds[wp++] = e;
        }
    }
    *out_veh_count = wv;
    *out_ped_count = wp;
    return true;
}

/* Optional Stage 2 per-entity flags trailer encoder (backward-compatible <= 1200 B MTU). */
static inline size_t mycp_world_sync_encode_with_flags(
    uint32_t host_peer_id,
    const mycp_world_entry_wire_t *vehs,
    const uint8_t *veh_flags,
    size_t veh_count,
    const mycp_world_entry_wire_t *peds,
    const uint8_t *ped_flags,
    size_t ped_count,
    uint8_t *out_buf,
    size_t out_cap
) {
    size_t base_len = mycp_world_sync_encode(
        host_peer_id, vehs, veh_count, peds, ped_count, out_buf, out_cap
    );
    size_t vc;
    size_t pc;
    size_t total;
    size_t i;
    bool any_flag = false;
    if (base_len == 0u) return 0u;
    vc = (size_t)out_buf[6];
    pc = (size_t)out_buf[7];
    total = vc + pc;
    for (i = 0u; i < vc; ++i) {
        if (veh_flags && veh_flags[i] != 0u) any_flag = true;
    }
    for (i = 0u; i < pc; ++i) {
        if (ped_flags && ped_flags[i] != 0u) any_flag = true;
    }
    if (!any_flag) return base_len;
    if (out_cap < base_len + total || base_len + total > MYCP_MAX_UDP_PAYLOAD) return 0u;
    for (i = 0u; i < vc; ++i) {
        out_buf[base_len + i] = veh_flags ? veh_flags[i] : 0u;
    }
    for (i = 0u; i < pc; ++i) {
        out_buf[base_len + vc + i] = ped_flags ? ped_flags[i] : 0u;
    }
    return base_len + total;
}

/* Optional Stage 2 per-entity flags trailer decoder (defaults to 0 for legacy pre-v4.0.0 packets). */
static inline bool mycp_world_sync_decode_with_flags(
    const uint8_t *buf,
    size_t len,
    uint32_t *out_host_peer_id,
    mycp_world_entry_wire_t *out_vehs,
    uint8_t *out_veh_flags,
    size_t max_vehs,
    size_t *out_veh_count,
    mycp_world_entry_wire_t *out_peds,
    uint8_t *out_ped_flags,
    size_t max_peds,
    size_t *out_ped_count
) {
    size_t vc;
    size_t pc;
    size_t total;
    size_t base_len;
    bool has_trailer;
    size_t i;
    size_t wv = 0u;
    size_t wp = 0u;
    if (!buf || !out_host_peer_id || !out_veh_count || !out_ped_count) return false;
    if (len < 12u || len > MYCP_MAX_UDP_PAYLOAD) return false;
    if (buf[0] != MYCP_MAGIC_0 || buf[1] != MYCP_MAGIC_1 || buf[2] != MYCP_MAGIC_2 || buf[3] != MYCP_MAGIC_3) {
        return false;
    }
    if (buf[4] != MYCP_PROTO_VER || buf[5] != MYCP_PKT_WORLD_SYNC) return false;
    vc = (size_t)buf[6];
    if (vc > MYCP_WORLD_SYNC_MAX_PER_PACKET) vc = MYCP_WORLD_SYNC_MAX_PER_PACKET;
    pc = (size_t)buf[7];
    if (pc > MYCP_WORLD_SYNC_MAX_PER_PACKET - vc) pc = MYCP_WORLD_SYNC_MAX_PER_PACKET - vc;
    total = vc + pc;
    base_len = 12u + total * MYCP_WORLD_ENTRY_SIZE;
    if (len < base_len) return false;
    has_trailer = (total > 0u) && (len >= base_len + total);
    *out_host_peer_id = mycp_get_u32_le(buf + 8);
    for (i = 0u; i < total; ++i) {
        size_t off = 12u + i * MYCP_WORLD_ENTRY_SIZE;
        mycp_world_entry_wire_t e;
        uint8_t fl = has_trailer ? buf[base_len + i] : 0u;
        e.net_id = mycp_get_u32_le(buf + off);
        e.model_hash = mycp_get_u64_le(buf + off + 4u);
        e.pos[0] = mycp_get_f32_le(buf + off + 12u);
        e.pos[1] = mycp_get_f32_le(buf + off + 16u);
        e.pos[2] = mycp_get_f32_le(buf + off + 20u);
        e.heading_q = (int16_t)mycp_get_u16_le(buf + off + 24u);
        e.vel_q[0] = (int16_t)mycp_get_u16_le(buf + off + 26u);
        e.vel_q[1] = (int16_t)mycp_get_u16_le(buf + off + 28u);
        e.vel_q[2] = (int16_t)mycp_get_u16_le(buf + off + 30u);
        if (!mycp_is_valid_pos3(e.pos) || e.model_hash == 0u) continue;
        if (i < vc) {
            if (out_vehs && wv < max_vehs) {
                out_vehs[wv] = e;
                if (out_veh_flags) out_veh_flags[wv] = fl;
                wv++;
            }
        } else {
            if (out_peds && wp < max_peds) {
                out_peds[wp] = e;
                if (out_ped_flags) out_ped_flags[wp] = fl;
                wp++;
            }
        }
    }
    *out_veh_count = wv;
    *out_ped_count = wp;
    return true;
}

/* =========================================================================
 * MYCP v3 Packet 6: PKT_STATE_BAG (PedAppearance, VehAppearance, PlayerMeta)
 * ========================================================================= */

static inline size_t mycp_state_bag_encode(const mycp_state_bag_t *pkt, uint8_t *out_buf, size_t out_cap) {
    size_t plen = 0u;
    size_t i;
    if (!pkt || !out_buf || out_cap < 16u) return 0u;
    out_buf[0] = MYCP_MAGIC_0;
    out_buf[1] = MYCP_MAGIC_1;
    out_buf[2] = MYCP_MAGIC_2;
    out_buf[3] = MYCP_MAGIC_3;
    out_buf[4] = MYCP_PROTO_VER;
    out_buf[5] = MYCP_PKT_STATE_BAG;
    out_buf[6] = pkt->bag_kind;
    out_buf[7] = pkt->flags;
    mycp_put_u32_le(out_buf + 8, pkt->peer_id);
    mycp_put_u16_le(out_buf + 12, pkt->bag_seq);

    switch (pkt->bag_kind) {
    case MYCP_BAG_PED_APPEARANCE: {
        size_t count = pkt->data.ped_appearance.item_count;
        if (count > MYCP_MAX_PED_OUTFIT_ITEMS) count = MYCP_MAX_PED_OUTFIT_ITEMS;
        plen = 18u + count * 8u;
        if (out_cap < 16u + plen) return 0u;
        mycp_put_u64_le(out_buf + 16, pkt->data.ped_appearance.ped_model_hash);
        mycp_put_u32_le(out_buf + 24, pkt->data.ped_appearance.outfit_hash);
        mycp_put_u32_le(out_buf + 28, pkt->data.ped_appearance.walk_arch_hash);
        out_buf[32] = (uint8_t)count;
        out_buf[33] = 0u;
        for (i = 0u; i < count; ++i) {
            mycp_put_u32_le(out_buf + 34u + i * 8u, pkt->data.ped_appearance.items[i].slot_hash);
            mycp_put_u32_le(out_buf + 38u + i * 8u, pkt->data.ped_appearance.items[i].value_hash);
        }
        break;
    }
    case MYCP_BAG_VEH_APPEARANCE: {
        size_t count = pkt->data.veh_appearance.mod_count;
        if (count > MYCP_MAX_VEH_MOD_ITEMS) count = MYCP_MAX_VEH_MOD_ITEMS;
        plen = 38u + count * 8u;
        if (out_cap < 16u + plen) return 0u;
        mycp_put_u64_le(out_buf + 16, pkt->data.veh_appearance.veh_model_hash);
        memcpy(out_buf + 24, pkt->data.veh_appearance.primary_rgb, 3u);
        memcpy(out_buf + 27, pkt->data.veh_appearance.secondary_rgb, 3u);
        memcpy(out_buf + 30, pkt->data.veh_appearance.pearl_rgb, 3u);
        memcpy(out_buf + 33, pkt->data.veh_appearance.wheel_rgb, 3u);
        memcpy(out_buf + 36, pkt->data.veh_appearance.neon_rgb, 3u);
        out_buf[39] = pkt->data.veh_appearance.neon_flags;
        memcpy(out_buf + 40, pkt->data.veh_appearance.plate, 8u);
        mycp_put_u32_le(out_buf + 48, pkt->data.veh_appearance.mod_kit);
        out_buf[52] = (uint8_t)count;
        out_buf[53] = 0u;
        for (i = 0u; i < count; ++i) {
            mycp_put_u32_le(out_buf + 54u + i * 8u, pkt->data.veh_appearance.mods[i].slot_hash);
            mycp_put_u32_le(out_buf + 58u + i * 8u, pkt->data.veh_appearance.mods[i].value_hash);
        }
        break;
    }
    case MYCP_BAG_PLAYER_META: {
        size_t nlen = pkt->data.player_meta.name_len;
        if (nlen > MYCP_MAX_PLAYER_META_NAME) nlen = MYCP_MAX_PLAYER_META_NAME;
        plen = 5u + nlen;
        if (out_cap < 16u + plen) return 0u;
        out_buf[16] = pkt->data.player_meta.platform;
        out_buf[17] = pkt->data.player_meta.protag_slot > 2u ? 2u : pkt->data.player_meta.protag_slot;
        out_buf[18] = pkt->data.player_meta.friendly_fire ? 1u : 0u;
        out_buf[19] = pkt->data.player_meta.party_role;
        out_buf[20] = (uint8_t)nlen;
        if (nlen > 0u) memcpy(out_buf + 21, pkt->data.player_meta.display_name, nlen);
        break;
    }
    default:
        return 0u;
    }
    mycp_put_u16_le(out_buf + 14, (uint16_t)plen);
    return 16u + plen;
}

static inline bool mycp_state_bag_decode(const uint8_t *buf, size_t len, mycp_state_bag_t *out_pkt) {
    size_t plen;
    size_t i;
    if (!buf || !out_pkt || len < 16u || len > MYCP_MAX_UDP_PAYLOAD) return false;
    if (buf[0] != MYCP_MAGIC_0 || buf[1] != MYCP_MAGIC_1 || buf[2] != MYCP_MAGIC_2 || buf[3] != MYCP_MAGIC_3) {
        return false;
    }
    if (buf[4] != MYCP_PROTO_VER || buf[5] != MYCP_PKT_STATE_BAG) return false;
    plen = (size_t)mycp_get_u16_le(buf + 14);
    if (len < 16u + plen) return false;

    memset(out_pkt, 0, sizeof(*out_pkt));
    out_pkt->bag_kind = buf[6];
    out_pkt->flags = buf[7];
    out_pkt->peer_id = mycp_get_u32_le(buf + 8);
    out_pkt->bag_seq = mycp_get_u16_le(buf + 12);

    switch (out_pkt->bag_kind) {
    case MYCP_BAG_PED_APPEARANCE: {
        size_t count;
        if (plen < 18u) return false;
        count = (size_t)buf[32];
        if (count > MYCP_MAX_PED_OUTFIT_ITEMS || plen < 18u + count * 8u) return false;
        out_pkt->data.ped_appearance.ped_model_hash = mycp_get_u64_le(buf + 16);
        out_pkt->data.ped_appearance.outfit_hash = mycp_get_u32_le(buf + 24);
        out_pkt->data.ped_appearance.walk_arch_hash = mycp_get_u32_le(buf + 28);
        out_pkt->data.ped_appearance.item_count = (uint8_t)count;
        for (i = 0u; i < count; ++i) {
            out_pkt->data.ped_appearance.items[i].slot_hash = mycp_get_u32_le(buf + 34u + i * 8u);
            out_pkt->data.ped_appearance.items[i].value_hash = mycp_get_u32_le(buf + 38u + i * 8u);
        }
        return true;
    }
    case MYCP_BAG_VEH_APPEARANCE: {
        size_t count;
        if (plen < 38u) return false;
        count = (size_t)buf[52];
        if (count > MYCP_MAX_VEH_MOD_ITEMS || plen < 38u + count * 8u) return false;
        out_pkt->data.veh_appearance.veh_model_hash = mycp_get_u64_le(buf + 16);
        memcpy(out_pkt->data.veh_appearance.primary_rgb, buf + 24, 3u);
        memcpy(out_pkt->data.veh_appearance.secondary_rgb, buf + 27, 3u);
        memcpy(out_pkt->data.veh_appearance.pearl_rgb, buf + 30, 3u);
        memcpy(out_pkt->data.veh_appearance.wheel_rgb, buf + 33, 3u);
        memcpy(out_pkt->data.veh_appearance.neon_rgb, buf + 36, 3u);
        out_pkt->data.veh_appearance.neon_flags = buf[39];
        memcpy(out_pkt->data.veh_appearance.plate, buf + 40, 8u);
        out_pkt->data.veh_appearance.mod_kit = mycp_get_u32_le(buf + 48);
        out_pkt->data.veh_appearance.mod_count = (uint8_t)count;
        for (i = 0u; i < count; ++i) {
            out_pkt->data.veh_appearance.mods[i].slot_hash = mycp_get_u32_le(buf + 54u + i * 8u);
            out_pkt->data.veh_appearance.mods[i].value_hash = mycp_get_u32_le(buf + 58u + i * 8u);
        }
        return true;
    }
    case MYCP_BAG_PLAYER_META: {
        size_t nlen;
        if (plen < 5u) return false;
        nlen = (size_t)buf[20];
        if (nlen > MYCP_MAX_PLAYER_META_NAME || plen < 5u + nlen) return false;
        out_pkt->data.player_meta.platform =
            buf[16] <= MYCP_PLATFORM_LINUX_PROTON ? buf[16] : (uint8_t)MYCP_PLATFORM_UNKNOWN;
        out_pkt->data.player_meta.protag_slot = buf[17] > 2u ? 2u : buf[17];
        out_pkt->data.player_meta.friendly_fire = (buf[18] != 0u);
        out_pkt->data.player_meta.party_role = buf[19];
        out_pkt->data.player_meta.name_len = (uint8_t)nlen;
        if (nlen > 0u) memcpy(out_pkt->data.player_meta.display_name, buf + 21, nlen);
        out_pkt->data.player_meta.display_name[nlen] = '\0';
        return true;
    }
    default:
        return false;
    }
}

/* =========================================================================
 * MYCP v3 Packet 7: PKT_STORY_SYNC (All 5 Sub-Kinds)
 * ========================================================================= */

static inline size_t mycp_story_sync_encode(const mycp_story_sync_t *pkt, uint8_t *out_buf, size_t out_cap) {
    size_t plen = 0u;
    size_t i;
    if (!pkt || !out_buf || out_cap < 16u) return 0u;
    out_buf[0] = MYCP_MAGIC_0;
    out_buf[1] = MYCP_MAGIC_1;
    out_buf[2] = MYCP_MAGIC_2;
    out_buf[3] = MYCP_MAGIC_3;
    out_buf[4] = MYCP_PROTO_VER;
    out_buf[5] = MYCP_PKT_STORY_SYNC;
    out_buf[6] = pkt->msg_kind;
    out_buf[7] = pkt->flags;
    mycp_put_u32_le(out_buf + 8, pkt->peer_id);
    mycp_put_u16_le(out_buf + 12, pkt->seq);

    switch (pkt->msg_kind) {
    case MYCP_STORY_MISSION_STATE:
        plen = 36u;
        if (out_cap < 16u + plen) return 0u;
        mycp_put_u32_le(out_buf + 16, pkt->data.mission_state.mission_hash);
        mycp_put_u16_le(out_buf + 20, pkt->data.mission_state.stage);
        out_buf[22] = pkt->data.mission_state.active ? 1u : 0u;
        out_buf[23] = pkt->data.mission_state.cutscene_active ? 1u : 0u;
        out_buf[24] = pkt->data.mission_state.wanted_level > 5u ? 5u : pkt->data.mission_state.wanted_level;
        out_buf[25] = pkt->data.mission_state.has_objective ? 1u : 0u;
        out_buf[26] = pkt->data.mission_state.partner_protag_slot > 2u ? 2u : pkt->data.mission_state.partner_protag_slot;
        out_buf[27] = 0u;
        for (i = 0u; i < 3u; ++i) {
            mycp_put_f32_le(out_buf + 28u + i * 4u, pkt->data.mission_state.anchor_pos[i]);
            mycp_put_f32_le(out_buf + 40u + i * 4u, pkt->data.mission_state.objective_pos[i]);
        }
        break;
    case MYCP_STORY_CUTSCENE_SKIP_VOTE:
        plen = 8u;
        if (out_cap < 16u + plen) return 0u;
        mycp_put_u32_le(out_buf + 16, pkt->data.cutscene_skip.mission_hash);
        out_buf[20] = pkt->data.cutscene_skip.vote_skip ? 1u : 0u;
        out_buf[21] = pkt->data.cutscene_skip.votes_yes;
        out_buf[22] = pkt->data.cutscene_skip.votes_needed;
        out_buf[23] = 0u;
        break;
    case MYCP_STORY_MISSION_ENEMY_HIT:
        plen = 32u;
        if (out_cap < 16u + plen) return 0u;
        mycp_put_u64_le(out_buf + 16, pkt->data.enemy_hit.model_hash);
        for (i = 0u; i < 3u; ++i) {
            mycp_put_f32_le(out_buf + 24u + i * 4u, pkt->data.enemy_hit.pos[i]);
        }
        mycp_put_f32_le(out_buf + 36, pkt->data.enemy_hit.damage);
        mycp_put_u32_le(out_buf + 40, pkt->data.enemy_hit.weapon_hash);
        out_buf[44] = pkt->data.enemy_hit.lethal ? 1u : 0u;
        out_buf[45] = 0u;
        out_buf[46] = 0u;
        out_buf[47] = 0u;
        break;
    case MYCP_STORY_MISSION_RETRY_SYNC:
        plen = 8u;
        if (out_cap < 16u + plen) return 0u;
        mycp_put_u32_le(out_buf + 16, pkt->data.retry_sync.mission_hash);
        out_buf[20] = pkt->data.retry_sync.retry_kind;
        mycp_put_u16_le(out_buf + 21, pkt->data.retry_sync.stage);
        out_buf[23] = 0u;
        break;
    case MYCP_STORY_MISSION_VEHICLE_SYNC:
        plen = 28u;
        if (out_cap < 16u + plen) return 0u;
        mycp_put_u64_le(out_buf + 16, pkt->data.vehicle_sync.model_hash);
        for (i = 0u; i < 3u; ++i) {
            mycp_put_f32_le(out_buf + 24u + i * 4u, pkt->data.vehicle_sync.pos[i]);
        }
        mycp_put_f32_le(out_buf + 36, pkt->data.vehicle_sync.heading);
        mycp_put_u32_le(out_buf + 40, pkt->data.vehicle_sync.net_tag);
        break;
    default:
        return 0u;
    }
    mycp_put_u16_le(out_buf + 14, (uint16_t)plen);
    return 16u + plen;
}

static inline bool mycp_story_sync_decode(const uint8_t *buf, size_t len, mycp_story_sync_t *out_pkt) {
    size_t plen;
    size_t i;
    if (!buf || !out_pkt || len < 16u || len > MYCP_MAX_UDP_PAYLOAD) return false;
    if (buf[0] != MYCP_MAGIC_0 || buf[1] != MYCP_MAGIC_1 || buf[2] != MYCP_MAGIC_2 || buf[3] != MYCP_MAGIC_3) {
        return false;
    }
    if (buf[4] != MYCP_PROTO_VER || buf[5] != MYCP_PKT_STORY_SYNC) return false;
    plen = (size_t)mycp_get_u16_le(buf + 14);
    if (len < 16u + plen) return false;

    memset(out_pkt, 0, sizeof(*out_pkt));
    out_pkt->msg_kind = buf[6];
    out_pkt->flags = buf[7];
    out_pkt->peer_id = mycp_get_u32_le(buf + 8);
    out_pkt->seq = mycp_get_u16_le(buf + 12);

    switch (out_pkt->msg_kind) {
    case MYCP_STORY_MISSION_STATE:
        if (plen < 36u) return false;
        out_pkt->data.mission_state.mission_hash = mycp_get_u32_le(buf + 16);
        out_pkt->data.mission_state.stage = mycp_get_u16_le(buf + 20);
        out_pkt->data.mission_state.active = (buf[22] != 0u);
        out_pkt->data.mission_state.cutscene_active = (buf[23] != 0u);
        out_pkt->data.mission_state.wanted_level = buf[24] > 5u ? 5u : buf[24];
        out_pkt->data.mission_state.has_objective = (buf[25] != 0u);
        out_pkt->data.mission_state.partner_protag_slot = buf[26] > 2u ? 2u : buf[26];
        for (i = 0u; i < 3u; ++i) {
            out_pkt->data.mission_state.anchor_pos[i] = mycp_get_f32_le(buf + 28u + i * 4u);
            out_pkt->data.mission_state.objective_pos[i] = mycp_get_f32_le(buf + 40u + i * 4u);
        }
        return mycp_is_valid_pos3(out_pkt->data.mission_state.anchor_pos)
            && mycp_is_valid_pos3(out_pkt->data.mission_state.objective_pos);
    case MYCP_STORY_CUTSCENE_SKIP_VOTE:
        if (plen < 8u) return false;
        out_pkt->data.cutscene_skip.mission_hash = mycp_get_u32_le(buf + 16);
        out_pkt->data.cutscene_skip.vote_skip = (buf[20] != 0u);
        out_pkt->data.cutscene_skip.votes_yes = buf[21];
        out_pkt->data.cutscene_skip.votes_needed = buf[22];
        return true;
    case MYCP_STORY_MISSION_ENEMY_HIT:
        if (plen < 32u) return false;
        out_pkt->data.enemy_hit.model_hash = mycp_get_u64_le(buf + 16);
        for (i = 0u; i < 3u; ++i) {
            out_pkt->data.enemy_hit.pos[i] = mycp_get_f32_le(buf + 24u + i * 4u);
        }
        out_pkt->data.enemy_hit.damage = mycp_get_f32_le(buf + 36);
        out_pkt->data.enemy_hit.weapon_hash = mycp_get_u32_le(buf + 40);
        out_pkt->data.enemy_hit.lethal = (buf[44] != 0u);
        return mycp_is_valid_pos3(out_pkt->data.enemy_hit.pos)
            && mycp_f32_is_finite(out_pkt->data.enemy_hit.damage)
            && out_pkt->data.enemy_hit.damage >= 0.0f
            && out_pkt->data.enemy_hit.damage <= 10000.0f;
    case MYCP_STORY_MISSION_RETRY_SYNC:
        if (plen < 8u) return false;
        out_pkt->data.retry_sync.mission_hash = mycp_get_u32_le(buf + 16);
        out_pkt->data.retry_sync.retry_kind = buf[20];
        out_pkt->data.retry_sync.stage = mycp_get_u16_le(buf + 21);
        return true;
    case MYCP_STORY_MISSION_VEHICLE_SYNC:
        if (plen < 28u) return false;
        out_pkt->data.vehicle_sync.model_hash = mycp_get_u64_le(buf + 16);
        for (i = 0u; i < 3u; ++i) {
            out_pkt->data.vehicle_sync.pos[i] = mycp_get_f32_le(buf + 24u + i * 4u);
        }
        out_pkt->data.vehicle_sync.heading = mycp_get_f32_le(buf + 36);
        out_pkt->data.vehicle_sync.net_tag = mycp_get_u32_le(buf + 40);
        return mycp_is_valid_pos3(out_pkt->data.vehicle_sync.pos)
            && mycp_f32_is_finite(out_pkt->data.vehicle_sync.heading);
    default:
        return false;
    }
}

/* =========================================================================
 * MYCP v3 Packet 8: PKT_PARTY_SYNC (All 5 Sub-Kinds)
 * ========================================================================= */

static inline size_t mycp_party_sync_encode(const mycp_party_sync_t *pkt, uint8_t *out_buf, size_t out_cap) {
    size_t plen = 0u;
    size_t i;
    if (!pkt || !out_buf || out_cap < 16u) return 0u;
    out_buf[0] = MYCP_MAGIC_0;
    out_buf[1] = MYCP_MAGIC_1;
    out_buf[2] = MYCP_MAGIC_2;
    out_buf[3] = MYCP_MAGIC_3;
    out_buf[4] = MYCP_PROTO_VER;
    out_buf[5] = MYCP_PKT_PARTY_SYNC;
    out_buf[6] = pkt->msg_kind;
    out_buf[7] = pkt->flags;
    mycp_put_u32_le(out_buf + 8, pkt->peer_id);
    mycp_put_u16_le(out_buf + 12, pkt->seq);

    switch (pkt->msg_kind) {
    case MYCP_PARTY_CHAOS_EVENT:
        plen = 16u;
        if (out_cap < 16u + plen) return 0u;
        out_buf[16] = pkt->data.chaos_event.event_id;
        out_buf[17] = 0u;
        out_buf[18] = 0u;
        out_buf[19] = 0u;
        mycp_put_u32_le(out_buf + 20, pkt->data.chaos_event.seed);
        mycp_put_u32_le(out_buf + 24, pkt->data.chaos_event.duration_ms);
        mycp_put_u32_le(out_buf + 28, pkt->data.chaos_event.interval_ms);
        break;
    case MYCP_PARTY_RACE_CONTROL:
        plen = 32u;
        if (out_cap < 16u + plen) return 0u;
        out_buf[16] = pkt->data.race_control.phase > MYCP_RACE_PHASE_FINISHED
            ? (uint8_t)MYCP_RACE_PHASE_FINISHED : pkt->data.race_control.phase;
        out_buf[17] = 0u;
        mycp_put_u16_le(out_buf + 18, pkt->data.race_control.countdown_ms);
        mycp_put_u32_le(out_buf + 20, pkt->data.race_control.race_id);
        for (i = 0u; i < 3u; ++i) {
            mycp_put_f32_le(out_buf + 24u + i * 4u, pkt->data.race_control.start_pos[i]);
            mycp_put_f32_le(out_buf + 36u + i * 4u, pkt->data.race_control.finish_pos[i]);
        }
        break;
    case MYCP_PARTY_RACE_PROGRESS:
        plen = 16u;
        if (out_cap < 16u + plen) return 0u;
        mycp_put_u32_le(out_buf + 16, pkt->data.race_progress.race_id);
        mycp_put_f32_le(out_buf + 20, pkt->data.race_progress.dist_to_finish_m);
        mycp_put_u32_le(out_buf + 24, pkt->data.race_progress.elapsed_ms);
        out_buf[28] = pkt->data.race_progress.finished ? 1u : 0u;
        out_buf[29] = 0u;
        out_buf[30] = 0u;
        out_buf[31] = 0u;
        break;
    case MYCP_PARTY_TAG_STATE:
        plen = 16u;
        if (out_cap < 16u + plen) return 0u;
        out_buf[16] = pkt->data.tag_state.active ? 1u : 0u;
        out_buf[17] = 0u;
        mycp_put_u16_le(out_buf + 18, pkt->data.tag_state.transfers);
        mycp_put_u32_le(out_buf + 20, pkt->data.tag_state.it_peer_id);
        mycp_put_u32_le(out_buf + 24, pkt->data.tag_state.round_rem_ms);
        mycp_put_u32_le(out_buf + 28, pkt->data.tag_state.mode_flags);
        break;
    case MYCP_PARTY_SPOONER_PROP_BATCH: {
        size_t count = pkt->data.spooner_batch.prop_count;
        if (count > MYCP_MAX_SPOONER_PROPS) count = MYCP_MAX_SPOONER_PROPS;
        plen = 8u + count * MYCP_SPOONER_PROP_SIZE;
        if (out_cap < 16u + plen) return 0u;
        mycp_put_u32_le(out_buf + 16, pkt->data.spooner_batch.batch_id);
        mycp_put_u16_le(out_buf + 20, pkt->data.spooner_batch.chunk_index);
        out_buf[22] = (uint8_t)count;
        out_buf[23] = pkt->data.spooner_batch.clear_existing ? 1u : 0u;
        for (i = 0u; i < count; ++i) {
            size_t off = 24u + i * MYCP_SPOONER_PROP_SIZE;
            const mycp_spooner_prop_wire_t *p = &pkt->data.spooner_batch.props[i];
            mycp_put_u64_le(out_buf + off, p->model_hash);
            mycp_put_f32_le(out_buf + off + 8u, p->pos[0]);
            mycp_put_f32_le(out_buf + off + 12u, p->pos[1]);
            mycp_put_f32_le(out_buf + off + 16u, p->pos[2]);
            mycp_put_f32_le(out_buf + off + 20u, p->rot_deg[0]);
            mycp_put_f32_le(out_buf + off + 24u, p->rot_deg[1]);
            mycp_put_f32_le(out_buf + off + 28u, p->rot_deg[2]);
        }
        break;
    }
    default:
        return 0u;
    }
    mycp_put_u16_le(out_buf + 14, (uint16_t)plen);
    return 16u + plen;
}

static inline bool mycp_party_sync_decode(const uint8_t *buf, size_t len, mycp_party_sync_t *out_pkt) {
    size_t plen;
    size_t i;
    if (!buf || !out_pkt || len < 16u || len > MYCP_MAX_UDP_PAYLOAD) return false;
    if (buf[0] != MYCP_MAGIC_0 || buf[1] != MYCP_MAGIC_1 || buf[2] != MYCP_MAGIC_2 || buf[3] != MYCP_MAGIC_3) {
        return false;
    }
    if (buf[4] != MYCP_PROTO_VER || buf[5] != MYCP_PKT_PARTY_SYNC) return false;
    plen = (size_t)mycp_get_u16_le(buf + 14);
    if (len < 16u + plen) return false;

    memset(out_pkt, 0, sizeof(*out_pkt));
    out_pkt->msg_kind = buf[6];
    out_pkt->flags = buf[7];
    out_pkt->peer_id = mycp_get_u32_le(buf + 8);
    out_pkt->seq = mycp_get_u16_le(buf + 12);

    switch (out_pkt->msg_kind) {
    case MYCP_PARTY_CHAOS_EVENT:
        if (plen < 16u) return false;
        out_pkt->data.chaos_event.event_id = buf[16];
        out_pkt->data.chaos_event.seed = mycp_get_u32_le(buf + 20);
        out_pkt->data.chaos_event.duration_ms = mycp_get_u32_le(buf + 24);
        out_pkt->data.chaos_event.interval_ms = mycp_get_u32_le(buf + 28);
        return true;
    case MYCP_PARTY_RACE_CONTROL:
        if (plen < 32u) return false;
        out_pkt->data.race_control.phase = buf[16] > MYCP_RACE_PHASE_FINISHED
            ? (uint8_t)MYCP_RACE_PHASE_FINISHED : buf[16];
        out_pkt->data.race_control.countdown_ms = mycp_get_u16_le(buf + 18);
        out_pkt->data.race_control.race_id = mycp_get_u32_le(buf + 20);
        for (i = 0u; i < 3u; ++i) {
            out_pkt->data.race_control.start_pos[i] = mycp_get_f32_le(buf + 24u + i * 4u);
            out_pkt->data.race_control.finish_pos[i] = mycp_get_f32_le(buf + 36u + i * 4u);
        }
        return mycp_is_valid_pos3(out_pkt->data.race_control.start_pos)
            && mycp_is_valid_pos3(out_pkt->data.race_control.finish_pos);
    case MYCP_PARTY_RACE_PROGRESS:
        if (plen < 16u) return false;
        out_pkt->data.race_progress.race_id = mycp_get_u32_le(buf + 16);
        out_pkt->data.race_progress.dist_to_finish_m = mycp_get_f32_le(buf + 20);
        out_pkt->data.race_progress.elapsed_ms = mycp_get_u32_le(buf + 24);
        out_pkt->data.race_progress.finished = (buf[28] != 0u);
        return mycp_f32_is_finite(out_pkt->data.race_progress.dist_to_finish_m)
            && out_pkt->data.race_progress.dist_to_finish_m >= 0.0f;
    case MYCP_PARTY_TAG_STATE:
        if (plen < 16u) return false;
        out_pkt->data.tag_state.active = (buf[16] != 0u);
        out_pkt->data.tag_state.transfers = mycp_get_u16_le(buf + 18);
        out_pkt->data.tag_state.it_peer_id = mycp_get_u32_le(buf + 20);
        out_pkt->data.tag_state.round_rem_ms = mycp_get_u32_le(buf + 24);
        out_pkt->data.tag_state.mode_flags = mycp_get_u32_le(buf + 28);
        return true;
    case MYCP_PARTY_SPOONER_PROP_BATCH: {
        size_t count;
        if (plen < 8u) return false;
        count = (size_t)buf[22];
        if (count > MYCP_MAX_SPOONER_PROPS || plen < 8u + count * MYCP_SPOONER_PROP_SIZE) return false;
        out_pkt->data.spooner_batch.batch_id = mycp_get_u32_le(buf + 16);
        out_pkt->data.spooner_batch.chunk_index = mycp_get_u16_le(buf + 20);
        out_pkt->data.spooner_batch.prop_count = (uint8_t)count;
        out_pkt->data.spooner_batch.clear_existing = (buf[23] != 0u);
        for (i = 0u; i < count; ++i) {
            size_t off = 24u + i * MYCP_SPOONER_PROP_SIZE;
            size_t j;
            mycp_spooner_prop_wire_t *p = &out_pkt->data.spooner_batch.props[i];
            p->model_hash = mycp_get_u64_le(buf + off);
            p->pos[0] = mycp_get_f32_le(buf + off + 8u);
            p->pos[1] = mycp_get_f32_le(buf + off + 12u);
            p->pos[2] = mycp_get_f32_le(buf + off + 16u);
            p->rot_deg[0] = mycp_get_f32_le(buf + off + 20u);
            p->rot_deg[1] = mycp_get_f32_le(buf + off + 24u);
            p->rot_deg[2] = mycp_get_f32_le(buf + off + 28u);
            if (!mycp_is_valid_pos3(p->pos)) return false;
            for (j = 0u; j < 3u; ++j) {
                if (!mycp_f32_is_finite(p->rot_deg[j]) || mycp_f32_abs(p->rot_deg[j]) > 720.0f) {
                    return false;
                }
            }
        }
        return true;
    }
    default:
        return false;
    }
}

/* =========================================================================
 * MYCP v3 Packet 9: PKT_CHAT (Encode + Decode)
 * ========================================================================= */

static inline size_t mycp_chat_encode(
    uint32_t sender_peer_id,
    uint8_t platform,
    uint8_t flags,
    uint16_t seq,
    const char *name,
    const char *text,
    uint8_t *out_buf,
    size_t out_cap
) {
    size_t nlen = name ? strlen(name) : 0u;
    size_t tlen = text ? strlen(text) : 0u;
    if (nlen > MYCP_MAX_CHAT_NAME_BYTES) nlen = MYCP_MAX_CHAT_NAME_BYTES;
    if (tlen > MYCP_MAX_CHAT_TEXT_BYTES) tlen = MYCP_MAX_CHAT_TEXT_BYTES;
    if (!out_buf || tlen == 0u || out_cap < 16u + nlen + tlen) return 0u;
    out_buf[0] = MYCP_MAGIC_0;
    out_buf[1] = MYCP_MAGIC_1;
    out_buf[2] = MYCP_MAGIC_2;
    out_buf[3] = MYCP_MAGIC_3;
    out_buf[4] = MYCP_PROTO_VER;
    out_buf[5] = MYCP_PKT_CHAT;
    out_buf[6] = platform;
    out_buf[7] = flags;
    mycp_put_u32_le(out_buf + 8, sender_peer_id);
    mycp_put_u16_le(out_buf + 12, seq);
    out_buf[14] = (uint8_t)nlen;
    out_buf[15] = (uint8_t)tlen;
    if (nlen > 0u) memcpy(out_buf + 16, name, nlen);
    memcpy(out_buf + 16u + nlen, text, tlen);
    return 16u + nlen + tlen;
}

static inline bool mycp_chat_decode(const uint8_t *buf, size_t len, mycp_chat_t *out_chat) {
    size_t nlen;
    size_t tlen;
    if (!buf || !out_chat || len < 16u || len > MYCP_MAX_UDP_PAYLOAD) return false;
    if (buf[0] != MYCP_MAGIC_0 || buf[1] != MYCP_MAGIC_1 || buf[2] != MYCP_MAGIC_2 || buf[3] != MYCP_MAGIC_3) {
        return false;
    }
    if (buf[4] != MYCP_PROTO_VER || buf[5] != MYCP_PKT_CHAT) return false;
    nlen = (size_t)buf[14];
    tlen = (size_t)buf[15];
    if (nlen > MYCP_MAX_CHAT_NAME_BYTES || tlen == 0u || tlen > MYCP_MAX_CHAT_TEXT_BYTES) return false;
    if (len < 16u + nlen + tlen) return false;

    memset(out_chat, 0, sizeof(*out_chat));
    out_chat->platform = buf[6] <= MYCP_PLATFORM_LINUX_PROTON ? buf[6] : (uint8_t)MYCP_PLATFORM_UNKNOWN;
    out_chat->flags = buf[7];
    out_chat->sender_peer_id = mycp_get_u32_le(buf + 8);
    out_chat->seq = mycp_get_u16_le(buf + 12);
    out_chat->name_len = (uint8_t)nlen;
    out_chat->text_len = (uint8_t)tlen;
    if (nlen > 0u) memcpy(out_chat->name, buf + 16, nlen);
    out_chat->name[nlen] = '\0';
    memcpy(out_chat->text, buf + 16u + nlen, tlen);
    out_chat->text[tlen] = '\0';
    return true;
}

/* =========================================================================
 * MYCP v3 Packet 10: PKT_KILL_NOTICE (Encode + Decode)
 * ========================================================================= */

static inline size_t mycp_kill_notice_encode(
    const mycp_kill_notice_t *pkt,
    uint8_t *out_buf,
    size_t out_cap
) {
    size_t klen;
    size_t vlen;
    size_t wlen;
    if (!pkt || !out_buf) return 0u;
    klen = pkt->killer_len > MYCP_MAX_KILL_NAME_BYTES ? MYCP_MAX_KILL_NAME_BYTES : (size_t)pkt->killer_len;
    vlen = pkt->victim_len > MYCP_MAX_KILL_NAME_BYTES ? MYCP_MAX_KILL_NAME_BYTES : (size_t)pkt->victim_len;
    wlen = pkt->weapon_len > MYCP_MAX_KILL_WEAPON_BYTES ? MYCP_MAX_KILL_WEAPON_BYTES : (size_t)pkt->weapon_len;
    if (out_cap < 24u + klen + vlen + wlen) return 0u;

    out_buf[0] = MYCP_MAGIC_0;
    out_buf[1] = MYCP_MAGIC_1;
    out_buf[2] = MYCP_MAGIC_2;
    out_buf[3] = MYCP_MAGIC_3;
    out_buf[4] = MYCP_PROTO_VER;
    out_buf[5] = MYCP_PKT_KILL_NOTICE;
    out_buf[6] = pkt->flags;
    out_buf[7] = 0u;
    mycp_put_u32_le(out_buf + 8, pkt->killer_peer_id);
    mycp_put_u32_le(out_buf + 12, pkt->victim_peer_id);
    mycp_put_u32_le(out_buf + 16, pkt->weapon_hash);
    out_buf[20] = (uint8_t)klen;
    out_buf[21] = (uint8_t)vlen;
    out_buf[22] = (uint8_t)wlen;
    out_buf[23] = 0u;
    if (klen > 0u) memcpy(out_buf + 24u, pkt->killer, klen);
    if (vlen > 0u) memcpy(out_buf + 24u + klen, pkt->victim, vlen);
    if (wlen > 0u) memcpy(out_buf + 24u + klen + vlen, pkt->weapon, wlen);
    return 24u + klen + vlen + wlen;
}

static inline bool mycp_kill_notice_decode(const uint8_t *buf, size_t len, mycp_kill_notice_t *out_pkt) {
    size_t klen;
    size_t vlen;
    size_t wlen;
    if (!buf || !out_pkt || len < 24u || len > MYCP_MAX_UDP_PAYLOAD) return false;
    if (buf[0] != MYCP_MAGIC_0 || buf[1] != MYCP_MAGIC_1 || buf[2] != MYCP_MAGIC_2 || buf[3] != MYCP_MAGIC_3) {
        return false;
    }
    if (buf[4] != MYCP_PROTO_VER || buf[5] != MYCP_PKT_KILL_NOTICE) return false;
    klen = (size_t)buf[20];
    vlen = (size_t)buf[21];
    wlen = (size_t)buf[22];
    if (klen > MYCP_MAX_KILL_NAME_BYTES || vlen > MYCP_MAX_KILL_NAME_BYTES || wlen > MYCP_MAX_KILL_WEAPON_BYTES) {
        return false;
    }
    if (len < 24u + klen + vlen + wlen) return false;

    memset(out_pkt, 0, sizeof(*out_pkt));
    out_pkt->flags = buf[6];
    out_pkt->killer_peer_id = mycp_get_u32_le(buf + 8);
    out_pkt->victim_peer_id = mycp_get_u32_le(buf + 12);
    out_pkt->weapon_hash = mycp_get_u32_le(buf + 16);
    out_pkt->killer_len = (uint8_t)klen;
    out_pkt->victim_len = (uint8_t)vlen;
    out_pkt->weapon_len = (uint8_t)wlen;
    if (klen > 0u) memcpy(out_pkt->killer, buf + 24u, klen);
    out_pkt->killer[klen] = '\0';
    if (vlen > 0u) memcpy(out_pkt->victim, buf + 24u + klen, vlen);
    out_pkt->victim[vlen] = '\0';
    if (wlen > 0u) memcpy(out_pkt->weapon, buf + 24u + klen + vlen, wlen);
    out_pkt->weapon[wlen] = '\0';
    return true;
}

/* =========================================================================
 * MYRL v1 Common Header & Core Control Messages (1..=16)
 * ========================================================================= */

static inline void myrl_write_header(uint8_t *dst, uint8_t msg_kind, uint16_t payload_len) {
    dst[0] = MYRL_MAGIC_0;
    dst[1] = MYRL_MAGIC_1;
    dst[2] = MYRL_MAGIC_2;
    dst[3] = MYRL_MAGIC_3;
    dst[4] = MYRL_PROTO_VER;
    dst[5] = msg_kind;
    mycp_put_u16_le(dst + 6, payload_len);
}

static inline bool myrl_decode_header(const uint8_t *buf, size_t len, myrl_header_t *out_hdr) {
    if (!buf || !out_hdr || len < 8u || len > MYCP_MAX_UDP_PAYLOAD) return false;
    if (buf[0] != MYRL_MAGIC_0 || buf[1] != MYRL_MAGIC_1 || buf[2] != MYRL_MAGIC_2 || buf[3] != MYRL_MAGIC_3) {
        return false;
    }
    if (buf[4] != MYRL_PROTO_VER) return false;
    memcpy(out_hdr->magic, buf, 4u);
    out_hdr->version = buf[4];
    out_hdr->msg_kind = buf[5];
    out_hdr->payload_len = mycp_get_u16_le(buf + 6);
    return len >= (size_t)(8u + out_hdr->payload_len);
}

/* 1: MYRL_MSG_CREATE_ROOM */
static inline size_t myrl_encode_create_room(
    uint32_t peer_id,
    uint8_t platform,
    uint16_t local_lan_port,
    const char *host_name,
    uint8_t *out_buf,
    size_t out_cap
) {
    size_t nlen = host_name ? strlen(host_name) : 0u;
    size_t plen;
    if (nlen > MYRL_MAX_RELAY_NAME_BYTES) nlen = MYRL_MAX_RELAY_NAME_BYTES;
    plen = 8u + nlen;
    if (!out_buf || out_cap < 8u + plen) return 0u;
    myrl_write_header(out_buf, MYRL_MSG_CREATE_ROOM, (uint16_t)plen);
    mycp_put_u32_le(out_buf + 8, peer_id);
    out_buf[12] = platform;
    out_buf[13] = (uint8_t)nlen;
    mycp_put_u16_le(out_buf + 14, local_lan_port);
    if (nlen > 0u) memcpy(out_buf + 16, host_name, nlen);
    return 8u + plen;
}

/* 2: MYRL_MSG_ROOM_CREATED */
static inline size_t myrl_encode_room_created(
    const uint8_t room_code[6],
    uint8_t assigned_slot,
    const myrl_wire_addr_t *public_addr,
    uint8_t *out_buf,
    size_t out_cap
) {
    if (!room_code || !public_addr || !out_buf || out_cap < 36u) return 0u;
    myrl_write_header(out_buf, MYRL_MSG_ROOM_CREATED, 28u);
    memcpy(out_buf + 8, room_code, 6u);
    out_buf[14] = assigned_slot;
    out_buf[15] = 0u;
    mycp_write_wire_addr(out_buf + 16, public_addr);
    return 36u;
}

static inline bool myrl_decode_room_created(
    const uint8_t *buf,
    size_t len,
    uint8_t out_room_code[6],
    uint8_t *out_assigned_slot,
    myrl_wire_addr_t *out_public_addr
) {
    myrl_header_t hdr;
    if (!out_room_code || !out_assigned_slot || !out_public_addr) return false;
    if (!myrl_decode_header(buf, len, &hdr) || hdr.msg_kind != MYRL_MSG_ROOM_CREATED || hdr.payload_len < 28u) {
        return false;
    }
    if (!myrl_room_code_is_valid_raw(buf + 8)) return false;
    memcpy(out_room_code, buf + 8, 6u);
    *out_assigned_slot = buf[14];
    return mycp_read_wire_addr(buf + 16, out_public_addr);
}

/* 3: MYRL_MSG_JOIN_ROOM */
static inline size_t myrl_encode_join_room(
    const uint8_t room_code[6],
    uint32_t peer_id,
    uint8_t platform,
    uint16_t local_lan_port,
    const char *name,
    uint8_t *out_buf,
    size_t out_cap
) {
    size_t nlen = name ? strlen(name) : 0u;
    size_t plen;
    if (nlen > MYRL_MAX_RELAY_NAME_BYTES) nlen = MYRL_MAX_RELAY_NAME_BYTES;
    plen = 16u + nlen;
    if (!room_code || !out_buf || out_cap < 8u + plen) return 0u;
    myrl_write_header(out_buf, MYRL_MSG_JOIN_ROOM, (uint16_t)plen);
    memcpy(out_buf + 8, room_code, 6u);
    out_buf[14] = platform;
    out_buf[15] = (uint8_t)nlen;
    mycp_put_u32_le(out_buf + 16, peer_id);
    mycp_put_u16_le(out_buf + 20, local_lan_port);
    mycp_put_u16_le(out_buf + 22, 0u);
    if (nlen > 0u) memcpy(out_buf + 24, name, nlen);
    return 8u + plen;
}

/* 4: MYRL_MSG_ROOM_JOINED */
static inline size_t myrl_encode_room_joined(const myrl_room_joined_t *msg, uint8_t *out_buf, size_t out_cap) {
    size_t count;
    size_t plen;
    size_t i;
    if (!msg || !out_buf) return 0u;
    count = msg->peer_count > MYRL_MAX_LOBBY_PLAYERS ? MYRL_MAX_LOBBY_PLAYERS : (size_t)msg->peer_count;
    plen = 32u + count * MYRL_PEER_ENDPOINT_SIZE;
    if (out_cap < 8u + plen || 8u + plen > MYCP_MAX_UDP_PAYLOAD) return 0u;
    myrl_write_header(out_buf, MYRL_MSG_ROOM_JOINED, (uint16_t)plen);
    memcpy(out_buf + 8, msg->room_code, 6u);
    out_buf[14] = msg->assigned_slot;
    out_buf[15] = (uint8_t)count;
    mycp_put_u32_le(out_buf + 16, msg->host_peer_id);
    mycp_write_wire_addr(out_buf + 20, &msg->public_addr);
    for (i = 0u; i < count; ++i) {
        mycp_write_peer_endpoint(out_buf + 40u + i * MYRL_PEER_ENDPOINT_SIZE, &msg->peers[i]);
    }
    return 8u + plen;
}

static inline bool myrl_decode_room_joined(const uint8_t *buf, size_t len, myrl_room_joined_t *out_msg) {
    myrl_header_t hdr;
    size_t count;
    size_t i;
    if (!out_msg || !myrl_decode_header(buf, len, &hdr) || hdr.msg_kind != MYRL_MSG_ROOM_JOINED) {
        return false;
    }
    if (hdr.payload_len < 32u || !myrl_room_code_is_valid_raw(buf + 8)) return false;
    count = (size_t)buf[15];
    if (count > MYRL_MAX_LOBBY_PLAYERS || hdr.payload_len < 32u + count * MYRL_PEER_ENDPOINT_SIZE) {
        return false;
    }
    memset(out_msg, 0, sizeof(*out_msg));
    memcpy(out_msg->room_code, buf + 8, 6u);
    out_msg->assigned_slot = buf[14];
    out_msg->peer_count = (uint8_t)count;
    out_msg->host_peer_id = mycp_get_u32_le(buf + 16);
    if (!mycp_read_wire_addr(buf + 20, &out_msg->public_addr)) return false;
    for (i = 0u; i < count; ++i) {
        if (!mycp_read_peer_endpoint(buf + 40u + i * MYRL_PEER_ENDPOINT_SIZE, &out_msg->peers[i])) {
            return false;
        }
    }
    return true;
}

/* 5: MYRL_MSG_PEER_INTRO */
static inline size_t myrl_encode_peer_intro(
    const uint8_t room_code[6],
    const myrl_peer_endpoint_t *peer,
    uint8_t *out_buf,
    size_t out_cap
) {
    if (!room_code || !peer || !out_buf || out_cap < 68u) return 0u;
    myrl_write_header(out_buf, MYRL_MSG_PEER_INTRO, 60u);
    memcpy(out_buf + 8, room_code, 6u);
    mycp_put_u16_le(out_buf + 14, 0u);
    mycp_write_peer_endpoint(out_buf + 16, peer);
    return 68u;
}

static inline bool myrl_decode_peer_intro(
    const uint8_t *buf,
    size_t len,
    uint8_t out_room_code[6],
    myrl_peer_endpoint_t *out_peer
) {
    myrl_header_t hdr;
    if (!out_room_code || !out_peer) return false;
    if (!myrl_decode_header(buf, len, &hdr) || hdr.msg_kind != MYRL_MSG_PEER_INTRO || hdr.payload_len < 60u) {
        return false;
    }
    if (!myrl_room_code_is_valid_raw(buf + 8)) return false;
    memcpy(out_room_code, buf + 8, 6u);
    return mycp_read_peer_endpoint(buf + 16, out_peer);
}

/* 6: MYRL_MSG_RELAY_FORWARD (Encode + Zero-Copy Peek/Unwrap) */
static inline size_t myrl_encode_relay_forward(
    const uint8_t room_code[6],
    uint32_t sender_peer_id,
    uint32_t target_peer_id,
    const uint8_t *inner_payload,
    size_t inner_len,
    uint8_t *out_buf,
    size_t out_cap
) {
    size_t plen;
    if (!room_code || !inner_payload || inner_len == 0u || inner_len > MYRL_MAX_INNER_PAYLOAD) return 0u;
    plen = 16u + inner_len;
    if (!out_buf || out_cap < 8u + plen || 8u + plen > MYCP_MAX_UDP_PAYLOAD) return 0u;
    myrl_write_header(out_buf, MYRL_MSG_RELAY_FORWARD, (uint16_t)plen);
    memcpy(out_buf + 8, room_code, 6u);
    mycp_put_u16_le(out_buf + 14, 0u);
    mycp_put_u32_le(out_buf + 16, sender_peer_id);
    mycp_put_u32_le(out_buf + 20, target_peer_id);
    memcpy(out_buf + 24, inner_payload, inner_len);
    return 8u + plen;
}

static inline bool myrl_peek_relay_forward(
    const uint8_t *buf,
    size_t len,
    myrl_relay_forward_view_t *out_view
) {
    myrl_header_t hdr;
    size_t inner_len;
    if (!out_view || len < 25u || !myrl_decode_header(buf, len, &hdr)) return false;
    if (hdr.msg_kind != MYRL_MSG_RELAY_FORWARD || hdr.payload_len < 17u) return false;
    inner_len = (size_t)hdr.payload_len - 16u;
    if (inner_len == 0u || inner_len > MYRL_MAX_INNER_PAYLOAD) return false;
    if (!myrl_room_code_is_valid_raw(buf + 8)) return false;
    memcpy(out_view->room_code, buf + 8, 6u);
    out_view->sender_peer_id = mycp_get_u32_le(buf + 16);
    out_view->target_peer_id = mycp_get_u32_le(buf + 20);
    out_view->inner_payload = buf + 24;
    out_view->inner_len = inner_len;
    out_view->total_frame_len = 8u + (size_t)hdr.payload_len;
    return true;
}

/* 7: MYRL_MSG_HEARTBEAT */
static inline size_t myrl_encode_heartbeat(
    const uint8_t room_code[6],
    uint32_t peer_id,
    uint32_t tx_stamp_ms,
    uint8_t *out_buf,
    size_t out_cap
) {
    if (!room_code || !out_buf || out_cap < 24u) return 0u;
    myrl_write_header(out_buf, MYRL_MSG_HEARTBEAT, 16u);
    memcpy(out_buf + 8, room_code, 6u);
    mycp_put_u16_le(out_buf + 14, 0u);
    mycp_put_u32_le(out_buf + 16, peer_id);
    mycp_put_u32_le(out_buf + 20, tx_stamp_ms);
    return 24u;
}

static inline bool myrl_decode_heartbeat(
    const uint8_t *buf,
    size_t len,
    uint8_t out_room_code[6],
    uint32_t *out_peer_id,
    uint32_t *out_tx_stamp_ms
) {
    myrl_header_t hdr;
    if (!out_room_code || !out_peer_id || !out_tx_stamp_ms) return false;
    if (!myrl_decode_header(buf, len, &hdr) || hdr.msg_kind != MYRL_MSG_HEARTBEAT || hdr.payload_len < 16u) {
        return false;
    }
    if (!myrl_room_code_is_valid_raw(buf + 8)) return false;
    memcpy(out_room_code, buf + 8, 6u);
    *out_peer_id = mycp_get_u32_le(buf + 16);
    *out_tx_stamp_ms = mycp_get_u32_le(buf + 20);
    return true;
}

/* 8: MYRL_MSG_LEAVE_ROOM */
static inline size_t myrl_encode_leave_room(
    const uint8_t room_code[6],
    uint32_t peer_id,
    uint8_t *out_buf,
    size_t out_cap
) {
    if (!room_code || !out_buf || out_cap < 20u) return 0u;
    myrl_write_header(out_buf, MYRL_MSG_LEAVE_ROOM, 12u);
    memcpy(out_buf + 8, room_code, 6u);
    mycp_put_u16_le(out_buf + 14, 0u);
    mycp_put_u32_le(out_buf + 16, peer_id);
    return 20u;
}

/* 9: MYRL_MSG_ROOM_ERROR */
static inline bool myrl_decode_room_error(
    const uint8_t *buf,
    size_t len,
    uint8_t *out_err_code,
    char out_msg[MYRL_MAX_ERROR_MSG_BYTES + 1u]
) {
    myrl_header_t hdr;
    size_t mlen;
    if (!out_err_code || !out_msg) return false;
    if (!myrl_decode_header(buf, len, &hdr) || hdr.msg_kind != MYRL_MSG_ROOM_ERROR || hdr.payload_len < 2u) {
        return false;
    }
    *out_err_code = buf[8];
    mlen = (size_t)buf[9];
    if (mlen > MYRL_MAX_ERROR_MSG_BYTES || hdr.payload_len < 2u + mlen) return false;
    if (mlen > 0u) memcpy(out_msg, buf + 10, mlen);
    out_msg[mlen] = '\0';
    return true;
}

/* 10: MYRL_MSG_LIST_PUBLIC_ROOMS */
static inline size_t myrl_encode_list_public_rooms(uint8_t *out_buf, size_t out_cap) {
    if (!out_buf || out_cap < 8u) return 0u;
    myrl_write_header(out_buf, MYRL_MSG_LIST_PUBLIC_ROOMS, 0u);
    return 8u;
}

/* 11: MYRL_MSG_PUBLIC_ROOMS */
static inline bool myrl_decode_public_rooms(
    const uint8_t *buf,
    size_t len,
    myrl_public_room_t *out_rooms,
    size_t max_rooms,
    size_t *out_count
) {
    myrl_header_t hdr;
    size_t count;
    size_t pos;
    size_t end;
    size_t i;
    size_t written = 0u;
    if (!out_count || !myrl_decode_header(buf, len, &hdr) || hdr.msg_kind != MYRL_MSG_PUBLIC_ROOMS) {
        return false;
    }
    if (hdr.payload_len < 1u) return false;
    count = (size_t)buf[8];
    if (count > MYRL_MAX_PUBLIC_ROOMS) return false;
    pos = 9u;
    end = 8u + (size_t)hdr.payload_len;
    for (i = 0u; i < count; ++i) {
        size_t nlen;
        size_t hlen;
        myrl_public_room_t rm;
        if (pos + 11u > end) return false;
        if (!myrl_room_code_is_valid_raw(buf + pos)) return false;
        memset(&rm, 0, sizeof(rm));
        memcpy(rm.room_code, buf + pos, 6u);
        rm.player_count = buf[pos + 6u];
        rm.max_players = buf[pos + 7u];
        if (rm.max_players < 2u) rm.max_players = 2u;
        if (rm.max_players > MYRL_MAX_LOBBY_PLAYERS) rm.max_players = (uint8_t)MYRL_MAX_LOBBY_PLAYERS;
        rm.flags = buf[pos + 8u];
        nlen = (size_t)buf[pos + 9u];
        hlen = (size_t)buf[pos + 10u];
        if (nlen > MYRL_MAX_ROOM_NAME_BYTES || hlen > MYRL_MAX_HOST_NAME_BYTES) return false;
        pos += 11u;
        if (pos + nlen + hlen > end) return false;
        rm.name_len = (uint8_t)nlen;
        rm.host_name_len = (uint8_t)hlen;
        if (nlen > 0u) memcpy(rm.name, buf + pos, nlen);
        rm.name[nlen] = '\0';
        pos += nlen;
        if (hlen > 0u) memcpy(rm.host_name, buf + pos, hlen);
        rm.host_name[hlen] = '\0';
        pos += hlen;
        if (out_rooms && written < max_rooms) out_rooms[written++] = rm;
    }
    *out_count = written;
    return true;
}

/* 12: MYRL_MSG_SET_ROOM_META */
static inline size_t myrl_encode_set_room_meta(
    const uint8_t room_code[6],
    uint32_t peer_id,
    uint8_t flags,
    uint8_t max_players,
    const char *room_name,
    uint8_t *out_buf,
    size_t out_cap
) {
    size_t nlen = room_name ? strlen(room_name) : 0u;
    size_t plen;
    uint8_t mp = max_players;
    if (mp < 2u) mp = 2u;
    if (mp > MYRL_MAX_LOBBY_PLAYERS) mp = (uint8_t)MYRL_MAX_LOBBY_PLAYERS;
    if (nlen > MYRL_MAX_ROOM_NAME_BYTES) nlen = MYRL_MAX_ROOM_NAME_BYTES;
    plen = 13u + nlen;
    if (!room_code || !out_buf || out_cap < 8u + plen) return 0u;
    myrl_write_header(out_buf, MYRL_MSG_SET_ROOM_META, (uint16_t)plen);
    memcpy(out_buf + 8, room_code, 6u);
    out_buf[14] = flags;
    out_buf[15] = mp;
    mycp_put_u32_le(out_buf + 16, peer_id);
    out_buf[20] = (uint8_t)nlen;
    if (nlen > 0u) memcpy(out_buf + 21, room_name, nlen);
    return 8u + plen;
}

/* 13: MYRL_MSG_KICK_PEER */
static inline size_t myrl_encode_kick_peer(
    const uint8_t room_code[6],
    uint32_t host_peer_id,
    uint32_t target_peer_id,
    bool ban,
    uint8_t *out_buf,
    size_t out_cap
) {
    if (!room_code || !out_buf || out_cap < 24u) return 0u;
    myrl_write_header(out_buf, MYRL_MSG_KICK_PEER, 16u);
    memcpy(out_buf + 8, room_code, 6u);
    out_buf[14] = ban ? 1u : 0u;
    out_buf[15] = 0u;
    mycp_put_u32_le(out_buf + 16, host_peer_id);
    mycp_put_u32_le(out_buf + 20, target_peer_id);
    return 24u;
}

/* 14 & 15: MYRL_MSG_PING / MYRL_MSG_PONG */
static inline size_t myrl_encode_ping(uint32_t nonce, uint64_t client_ms, uint8_t *out_buf, size_t out_cap) {
    if (!out_buf || out_cap < 20u) return 0u;
    myrl_write_header(out_buf, MYRL_MSG_PING, 12u);
    mycp_put_u32_le(out_buf + 8, nonce);
    mycp_put_u64_le(out_buf + 12, client_ms);
    return 20u;
}

static inline bool myrl_decode_pong(
    const uint8_t *buf,
    size_t len,
    uint32_t *out_nonce,
    uint64_t *out_client_ms
) {
    myrl_header_t hdr;
    if (!out_nonce || !out_client_ms) return false;
    if (!myrl_decode_header(buf, len, &hdr) || hdr.msg_kind != MYRL_MSG_PONG || hdr.payload_len < 12u) {
        return false;
    }
    *out_nonce = mycp_get_u32_le(buf + 8);
    *out_client_ms = mycp_get_u64_le(buf + 12);
    return true;
}

/* 16: MYRL_MSG_PEER_REMOVED */
static inline bool myrl_decode_peer_removed(
    const uint8_t *buf,
    size_t len,
    uint8_t out_room_code[6],
    uint32_t *out_peer_id,
    bool *out_banned
) {
    myrl_header_t hdr;
    if (!out_room_code || !out_peer_id || !out_banned) return false;
    if (!myrl_decode_header(buf, len, &hdr) || hdr.msg_kind != MYRL_MSG_PEER_REMOVED || hdr.payload_len < 12u) {
        return false;
    }
    if (!myrl_room_code_is_valid_raw(buf + 8)) return false;
    memcpy(out_room_code, buf + 8, 6u);
    *out_banned = (buf[14] != 0u);
    *out_peer_id = mycp_get_u32_le(buf + 16);
    return true;
}

/* =========================================================================
 * MYRL v1 Wave 4 Extensions (17..=19): STUN Reflection, Multi-Region & Punch
 * ========================================================================= */

/* 17: MYRL_MSG_STUN_PROBE (24 bytes total) */
static inline size_t myrl_encode_stun_probe(
    uint32_t nonce,
    uint64_t client_ms,
    uint8_t probe_flags,
    uint8_t *out_buf,
    size_t out_cap
) {
    if (!out_buf || out_cap < 24u) return 0u;
    myrl_write_header(out_buf, MYRL_MSG_STUN_PROBE, MYRL_STUN_PROBE_SIZE);
    mycp_put_u32_le(out_buf + 8, nonce);
    mycp_put_u64_le(out_buf + 12, client_ms);
    out_buf[20] = probe_flags;
    out_buf[21] = 0u;
    out_buf[22] = 0u;
    out_buf[23] = 0u;
    return 24u;
}

static inline bool myrl_decode_stun_probe(
    const uint8_t *buf,
    size_t len,
    myrl_stun_probe_wire_t *out_probe
) {
    myrl_header_t hdr;
    if (!out_probe || !myrl_decode_header(buf, len, &hdr)) return false;
    if (hdr.msg_kind != MYRL_MSG_STUN_PROBE || hdr.payload_len < MYRL_STUN_PROBE_SIZE) return false;
    out_probe->nonce = mycp_get_u32_le(buf + 8);
    out_probe->client_ms = mycp_get_u64_le(buf + 12);
    out_probe->probe_flags = buf[20];
    out_probe->reserved[0] = 0u;
    out_probe->reserved[1] = 0u;
    out_probe->reserved[2] = 0u;
    return true;
}

/* 18: MYRL_MSG_STUN_REFLECT (48 bytes total) */
static inline size_t myrl_encode_stun_reflect(
    const myrl_stun_reflect_wire_t *msg,
    uint8_t *out_buf,
    size_t out_cap
) {
    if (!msg || !out_buf || out_cap < 48u) return 0u;
    myrl_write_header(out_buf, MYRL_MSG_STUN_REFLECT, MYRL_STUN_REFLECT_SIZE);
    mycp_put_u32_le(out_buf + 8, msg->nonce);
    mycp_put_u64_le(out_buf + 12, msg->client_ms);
    out_buf[20] = msg->region_id;
    out_buf[21] = msg->load_pct > 100u ? 100u : msg->load_pct;
    mycp_put_u16_le(out_buf + 22, msg->active_rooms);
    mycp_put_u16_le(out_buf + 24, msg->alt_stun_port);
    mycp_put_u16_le(out_buf + 26, 0u);
    mycp_write_wire_addr(out_buf + 28, &msg->observed_addr);
    return 48u;
}

static inline bool myrl_decode_stun_reflect(
    const uint8_t *buf,
    size_t len,
    myrl_stun_reflect_wire_t *out_msg
) {
    myrl_header_t hdr;
    if (!out_msg || !myrl_decode_header(buf, len, &hdr)) return false;
    if (hdr.msg_kind != MYRL_MSG_STUN_REFLECT || hdr.payload_len < MYRL_STUN_REFLECT_SIZE) return false;
    out_msg->nonce = mycp_get_u32_le(buf + 8);
    out_msg->client_ms = mycp_get_u64_le(buf + 12);
    out_msg->region_id = buf[20];
    out_msg->load_pct = buf[21] > 100u ? 100u : buf[21];
    out_msg->active_rooms = mycp_get_u16_le(buf + 22);
    out_msg->alt_stun_port = mycp_get_u16_le(buf + 24);
    out_msg->reserved = mycp_get_u16_le(buf + 26);
    return mycp_read_wire_addr(buf + 28, &out_msg->observed_addr);
}

/* 19: MYRL_MSG_PUNCH_SYNC (48 bytes total) */
static inline size_t myrl_encode_punch_sync(
    const myrl_punch_sync_wire_t *msg,
    uint8_t *out_buf,
    size_t out_cap
) {
    if (!msg || !out_buf || out_cap < 48u) return 0u;
    if (!myrl_room_code_is_valid_raw(msg->room_code)) return 0u;
    myrl_write_header(out_buf, MYRL_MSG_PUNCH_SYNC, MYRL_PUNCH_SYNC_SIZE);
    memcpy(out_buf + 8, msg->room_code, 6u);
    out_buf[14] = msg->nat_type;
    out_buf[15] = msg->punch_epoch;
    mycp_put_u32_le(out_buf + 16, msg->sender_peer_id);
    mycp_put_u32_le(out_buf + 20, msg->target_peer_id);
    mycp_write_wire_addr(out_buf + 24, &msg->local_lan_addr);
    mycp_put_u32_le(out_buf + 44, msg->tx_stamp_ms);
    return 48u;
}

static inline bool myrl_decode_punch_sync(
    const uint8_t *buf,
    size_t len,
    myrl_punch_sync_wire_t *out_msg
) {
    myrl_header_t hdr;
    if (!out_msg || !myrl_decode_header(buf, len, &hdr)) return false;
    if (hdr.msg_kind != MYRL_MSG_PUNCH_SYNC || hdr.payload_len < MYRL_PUNCH_SYNC_SIZE) return false;
    if (!myrl_room_code_is_valid_raw(buf + 8)) return false;
    memcpy(out_msg->room_code, buf + 8, 6u);
    out_msg->nat_type = buf[14] <= MYRL_NAT_SYMMETRIC ? buf[14] : (uint8_t)MYRL_NAT_UNKNOWN;
    out_msg->punch_epoch = buf[15];
    out_msg->sender_peer_id = mycp_get_u32_le(buf + 16);
    out_msg->target_peer_id = mycp_get_u32_le(buf + 20);
    if (!mycp_read_wire_addr(buf + 24, &out_msg->local_lan_addr)) return false;
    out_msg->tx_stamp_ms = mycp_get_u32_le(buf + 44);
    return true;
}

/* Classifies NAT type from two distinct STUN reflections (two regions or primary + alt stun port). */
static inline uint8_t myrl_classify_nat(
    const myrl_wire_addr_t *ref_a,
    const myrl_wire_addr_t *ref_b,
    uint16_t local_port
) {
    uint16_t delta;
    if (!ref_a || !ref_b) return MYRL_NAT_UNKNOWN;
    if (ref_a->family == MYRL_ADDR_FAMILY_NONE || ref_b->family == MYRL_ADDR_FAMILY_NONE) {
        return MYRL_NAT_UNKNOWN;
    }
    if (ref_a->family != ref_b->family || memcmp(ref_a->octets, ref_b->octets, 16u) != 0) {
        return MYRL_NAT_SYMMETRIC;
    }
    if (ref_a->port == ref_b->port) {
        return (local_port != 0u && ref_a->port == local_port) ? MYRL_NAT_OPEN : MYRL_NAT_CONE;
    }
    delta = (ref_a->port > ref_b->port)
        ? (uint16_t)(ref_a->port - ref_b->port)
        : (uint16_t)(ref_b->port - ref_a->port);
    return (delta <= 4u) ? MYRL_NAT_SEQUENTIAL : MYRL_NAT_SYMMETRIC;
}

#ifdef __cplusplus
}
#endif

#endif /* KARMA_MP_PROTO_H */
