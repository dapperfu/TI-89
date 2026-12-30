/* External control socket for TiEmu.
 *
 * Listens on 127.0.0.1:10073 (override with TIEMU_CTRL_PORT; 0 disables)
 * and accepts one text command per line:
 *   PING
 *   KEY <TIKEY_name> DOWN|UP|TAP
 *   TYPE <text>
 *   SCREENSHOT <path.png>
 * Replies with "OK\n" or "ERR <reason>\n".
 */

#ifdef HAVE_CONFIG_H
# include <config.h>
#endif

#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <arpa/inet.h>
#include <netinet/in.h>
#include <sys/socket.h>

#include <glib.h>
#include <gtk/gtk.h>

#include "extctrl.h"
#include "ti68k_int.h"
#include "keymap.h"
#include "calc.h"
#include "logging.h"

#define EXTCTRL_DEFAULT_PORT 10073

static int listen_fd = -1;

static void reply(GIOChannel *channel, const char *text)
{
	gsize written = 0;
	g_io_channel_write_chars(channel, text, -1, &written, NULL);
	g_io_channel_flush(channel, NULL);
}

static int lookup_key(const char *name)
{
	char prefixed[64];
	int key;

	key = keymap_string_to_value(tikeys, name);
	if (key != -1)
		return key;
	if (g_ascii_strncasecmp(name, "TIKEY_", 6) != 0) {
		gchar *up;
		g_snprintf(prefixed, sizeof(prefixed), "TIKEY_%s", name);
		up = g_ascii_strup(prefixed, -1);
		key = keymap_string_to_value(tikeys, up);
		g_free(up);
	}
	return key;
}

static gboolean release_key_cb(gpointer data)
{
	int key = GPOINTER_TO_INT(data);
	ti68k_kbd_set_key(key, 0);
	return FALSE;
}

static void handle_line(GIOChannel *channel, char *line)
{
	char *cmd, *arg, *rest;
	int key;

	g_strstrip(line);
	if (line[0] == '\0')
		return;

	cmd = line;
	arg = strchr(line, ' ');
	if (arg) {
		*arg++ = '\0';
		g_strstrip(arg);
	}

	if (!g_ascii_strcasecmp(cmd, "PING")) {
		reply(channel, "OK\n");
		return;
	}

	if (!img_loaded) {
		reply(channel, "ERR no image\n");
		return;
	}

	if (!g_ascii_strcasecmp(cmd, "KEY")) {
		if (!arg) {
			reply(channel, "ERR usage KEY <name> DOWN|UP|TAP\n");
			return;
		}
		rest = strchr(arg, ' ');
		if (!rest) {
			reply(channel, "ERR usage KEY <name> DOWN|UP|TAP\n");
			return;
		}
		*rest++ = '\0';
		g_strstrip(rest);
		key = lookup_key(arg);
		if (key < 0) {
			reply(channel, "ERR unknown key\n");
			return;
		}
		if (!g_ascii_strcasecmp(rest, "DOWN"))
			ti68k_kbd_set_key(key, 1);
		else if (!g_ascii_strcasecmp(rest, "UP"))
			ti68k_kbd_set_key(key, 0);
		else if (!g_ascii_strcasecmp(rest, "TAP")) {
			ti68k_kbd_set_key(key, 1);
			g_timeout_add(80, release_key_cb, GINT_TO_POINTER(key));
		} else {
			reply(channel, "ERR usage KEY <name> DOWN|UP|TAP\n");
			return;
		}
		reply(channel, "OK\n");
		return;
	}

	if (!g_ascii_strcasecmp(cmd, "TYPE")) {
		if (!arg || !ti68k_kbd_push_chars(arg)) {
			reply(channel, "ERR type failed\n");
			return;
		}
		reply(channel, "OK\n");
		return;
	}

	if (!g_ascii_strcasecmp(cmd, "SCREENSHOT")) {
		GdkPixbuf *pixbuf;
		GError *error = NULL;

		if (!arg || arg[0] == '\0') {
			reply(channel, "ERR usage SCREENSHOT <path>\n");
			return;
		}
		pixbuf = hid_copy_lcd();
		if (!pixbuf) {
			reply(channel, "ERR no lcd\n");
			return;
		}
		if (!gdk_pixbuf_save(pixbuf, arg, "png", &error, NULL)) {
			reply(channel, "ERR save failed\n");
			g_error_free(error);
			g_object_unref(pixbuf);
			return;
		}
		g_object_unref(pixbuf);
		reply(channel, "OK\n");
		return;
	}

	reply(channel, "ERR unknown command\n");
}

static gboolean client_cb(GIOChannel *channel, GIOCondition cond, gpointer data)
{
	gchar *line = NULL;
	gsize len = 0;
	GError *error = NULL;
	GIOStatus status;

	(void)data;
	if (cond & (G_IO_HUP | G_IO_ERR)) {
		g_io_channel_shutdown(channel, FALSE, NULL);
		g_io_channel_unref(channel);
		return FALSE;
	}

	status = g_io_channel_read_line(channel, &line, &len, NULL, &error);
	if (status == G_IO_STATUS_EOF || status == G_IO_STATUS_ERROR) {
		g_free(line);
		if (error)
			g_error_free(error);
		g_io_channel_shutdown(channel, FALSE, NULL);
		g_io_channel_unref(channel);
		return FALSE;
	}
	if (status == G_IO_STATUS_NORMAL && line)
		handle_line(channel, line);
	g_free(line);
	return TRUE;
}

static gboolean accept_cb(GIOChannel *channel, GIOCondition cond, gpointer data)
{
	int fd;
	GIOChannel *client;

	(void)channel;
	(void)cond;
	(void)data;
	fd = accept(listen_fd, NULL, NULL);
	if (fd < 0)
		return TRUE;
	client = g_io_channel_unix_new(fd);
	g_io_channel_set_encoding(client, NULL, NULL);
	g_io_channel_set_close_on_unref(client, TRUE);
	g_io_add_watch(client, G_IO_IN | G_IO_HUP | G_IO_ERR, client_cb, NULL);
	return TRUE;
}

void extctrl_init(void)
{
	struct sockaddr_in addr;
	int port;
	int one = 1;
	const char *env;
	GIOChannel *channel;

	env = g_getenv("TIEMU_CTRL_PORT");
	port = env ? atoi(env) : EXTCTRL_DEFAULT_PORT;
	if (port <= 0)
		return;

	listen_fd = socket(AF_INET, SOCK_STREAM, 0);
	if (listen_fd < 0)
		return;
	setsockopt(listen_fd, SOL_SOCKET, SO_REUSEADDR, &one, sizeof(one));

	memset(&addr, 0, sizeof(addr));
	addr.sin_family = AF_INET;
	addr.sin_port = htons((uint16_t)port);
	addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
	if (bind(listen_fd, (struct sockaddr *)&addr, sizeof(addr)) < 0 ||
	    listen(listen_fd, 4) < 0) {
		tiemu_warning("external control listen failed: %s", strerror(errno));
		close(listen_fd);
		listen_fd = -1;
		return;
	}

	channel = g_io_channel_unix_new(listen_fd);
	g_io_channel_set_encoding(channel, NULL, NULL);
	g_io_add_watch(channel, G_IO_IN, accept_cb, NULL);
	tiemu_info("external control on 127.0.0.1:%d", port);
}
