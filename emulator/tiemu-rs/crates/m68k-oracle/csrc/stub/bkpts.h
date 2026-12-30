/* Just enough of TiEmu's debugger types for newcpu.c to compile on its own. */
#include <stdint.h>
#include <stddef.h>
typedef struct GList { void *data; struct GList *next; } GList;
#define GPOINTER_TO_INT(p) ((int)(intptr_t)(p))
#define BK_CAUSE_EXCEPTION 1
struct oracle_bkpts { GList *exception; int id, type, mode; };
extern struct oracle_bkpts bkpts;
