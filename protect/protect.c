/* Heater protections for the stock V217 firmware (see docs/FIRMWARE_NOTES.md, "Heater options").
 *
 * heater_guard() runs every 20 ms from the firmware's control task, in place of its call to read_current(),
 * right before that task checks the fault flags and switches the heater off if any is set. It adds two checks:
 *   - "Check tip": the heater has been at full power for a while, the tip is far below the setpoint, and the
 *     measured temperature is not moving. The sensor reading can't be trusted, so stop heating.
 *     Taking the tip out clears it (stock code).
 *   - "MOS Err": the tip is far hotter than any setpoint. The controller is already asking for no power by
 *     then, so the heater switch itself must be stuck on: sound the repeating alarm. Stays until power-off.
 */
#include <stdint.h>

#define FAULT_NO_TIP 0x01u
#define FAULT_HEAT   0x10u /* stock "Short-Circ", a flag the stock firmware never sets; relabelled "Check tip" */
#define FAULT_MOS    0x20u /* stock "MOS Err": otherwise only set when there is voltage on the heater with no tip in */

#define TOO_HOT_C      500  /* highest setpoint is 450 */
#define TOO_HOT_MS     1000
#define DEFICIT_C      50   /* only judge while at least this far below the setpoint */
#define FULL_POWER_PCT 95
#define PHASE_OFF      5    /* control loop is waiting with the heater off, e.g. while the supply voltage changes */
#define MOVED_C        3    /* a change bigger than this shows the sensor is alive */
#define COLD_C         100  /* below this even a big tip on a weak supply warms up quickly */
#define COLD_MS        6000
#define WARM_MS        12000

struct status {                 /* 0x200002FC */
    uint8_t  pad0[0x1c];
    volatile uint32_t faults;   /* +0x1C */
    uint8_t  pad1[8];
    volatile uint8_t duty;      /* +0x28, controller output in % */
};
struct ctrl {                   /* *(0x2000009C) */
    volatile uint8_t phase;     /* +0 */
    uint8_t  pad0;
    volatile uint8_t enabled;   /* +2 */
    uint8_t  pad1[5];
    volatile float meas;        /* +8, measured tip temperature */
    uint8_t  pad2[0xac];
    volatile float target;      /* +0xB8 */
};
/* In the debug log's line buffer, which nothing uses once the log is off. Starts with unknown contents. */
struct state { uint32_t last; int32_t ref; uint32_t still_ms, hot_ms; };

#define ST ((struct status *)0x200002FC)
#define CT (*(struct ctrl **)0x2000009C)
#define S  ((struct state *)0x200044B8)

extern uint32_t now_ms(void);
extern int read_current(void);
extern void beep(int pattern);

__attribute__((section(".text.guard"), used)) int heater_guard(void)
{
    uint32_t now = now_ms(), dt = now - S->last;
    S->last = now;
    if (dt > 100) dt = 100;
    int t = (int)CT->meas;

    /* the reading is not updated while there is no tip */
    if (t < TOO_HOT_C || (ST->faults & FAULT_NO_TIP)) S->hot_ms = 0;
    else if (!(ST->faults & FAULT_MOS) && (S->hot_ms += dt) >= TOO_HOT_MS) {
        ST->faults |= FAULT_MOS;
        beep(5);
    }

    int moved = t - S->ref;
    if (ST->faults || !CT->enabled || ST->duty < FULL_POWER_PCT || (int)CT->target - t < DEFICIT_C ||
        moved > MOVED_C || moved < -MOVED_C) {
        S->ref = t;
        S->still_ms = 0;
    } else if (CT->phase != PHASE_OFF && (S->still_ms += dt) >= (t < COLD_C ? COLD_MS : WARM_MS)) {
        ST->faults |= FAULT_HEAT;
        beep(4);
    }
    return read_current();
}

__attribute__((section(".rodata.msg"), used)) const char heat_msg[] = "Check tip";
