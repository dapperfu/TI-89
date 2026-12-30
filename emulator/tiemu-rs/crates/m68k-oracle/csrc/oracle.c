/* Drives TiEmu's UAE core one instruction at a time over a mirrored 64 KiB memory.
 * SPDX-License-Identifier: GPL-2.0-or-later */
#include <stdlib.h>
#include <string.h>
#include <stdint.h>
#include "libuae.h"
#include "bkpts.h"
#include "ti68k_def.h"

struct oracle_bkpts bkpts;
struct oracle_tihw tihw;
int lastint_no;
int trace;
const char *symfile;

/* Slack on both sides: UAE follows raw host pointers past the PC. */
static uint8_t backing[0x30000];
#define MEM (backing + 0x10000)
#define A(x) ((x) & 0xffff)

uint8_t hw_get_byte(uint32_t a) { return MEM[A(a)]; }
uint16_t hw_get_word(uint32_t a) { return (MEM[A(a)] << 8) | MEM[A(a + 1)]; }
uint32_t hw_get_long(uint32_t a) { return ((uint32_t)hw_get_word(a) << 16) | hw_get_word(a + 2); }
static void mirror(uint32_t a) { backing[A(a)] = backing[0x20000 + A(a)] = MEM[A(a)]; }
void hw_put_byte(uint32_t a, uint8_t v) { MEM[A(a)] = v; mirror(a); }
void hw_put_word(uint32_t a, uint16_t v) { hw_put_byte(a, v >> 8); hw_put_byte(a + 1, v); }
void hw_put_long(uint32_t a, uint32_t v) { hw_put_word(a, v >> 16); hw_put_word(a + 2, v); }
uint8_t *hw_get_real_address(uint32_t a) { return MEM + A(a); }

void oracle_init(void) { init_m68k(); }
void oracle_load(const uint8_t *mem) {
    memcpy(backing, mem, 0x10000); memcpy(MEM, mem, 0x10000); memcpy(backing + 0x20000, mem, 0x10000);
}
const uint8_t *oracle_memory(void) { return MEM; }

/* regs: d0-7, a0-7 (a7 active), other stack pointer, sr, pc. */
uint32_t oracle_step(uint32_t *r) {
    uint32_t cycles, op;
    memcpy(regs.regs, r, 64);
    regs.spcflags = 0;
    regs.stopped = 0;
    regs.s = (r[17] >> 13) & 1;
    regs.sr = r[17];
    if (regs.s) { regs.isp = r[15]; regs.usp = r[16]; } else { regs.usp = r[15]; regs.isp = r[16]; }
    MakeFromSR();
    regs.spcflags = 0;
    m68k_setpc(r[18]);
    fill_prefetch_slow();
    op = regs.ir;
    cycles = (*cpufunctbl[op])(op) * 2;
    MakeSR();
    memcpy(r, regs.regs, 64);
    r[16] = regs.s ? regs.usp : regs.isp;
    r[17] = regs.sr;
    r[18] = m68k_getpc();
    r[19] = regs.stopped;
    return cycles;
}
