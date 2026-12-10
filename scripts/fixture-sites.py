#!/usr/bin/env python3
"""A web proxy that answers for every site itself, from one folder of pages, so a browser that
is told to use it shows pages under the addresses of sites without reaching any of them.
https://git.example/page.html and http://other.example/page.html both get FOLDER/page.html.

Usage: fixture-sites.py PORT FOLDER CERTIFICATE KEY
The certificate is what a site shows for https; the browser has to trust it for those sites.
"""
import functools
import http.server
import ssl
import sys
import urllib.parse


class FixtureSites(http.server.SimpleHTTPRequestHandler):
    def do_CONNECT(self):
        """A browser asks for a tunnel to an https site: the tunnel ends here, as that site."""
        self.send_response(200, "Connection established")
        self.end_headers()
        self.connection = self.server.tls.wrap_socket(self.connection, server_side=True)
        self.rfile = self.connection.makefile("rb", self.rbufsize)
        self.wfile = self.connection.makefile("wb", self.wbufsize)
        # The request for the page comes next, inside the tunnel.
        self.close_connection = False

    def translate_path(self, path):
        # A proxy is asked for a whole address; the file is named by the address's path alone.
        return super().translate_path(urllib.parse.urlsplit(path).path)

    def log_message(self, format, *args):
        pass


def main():
    port, folder, certificate, key = sys.argv[1:]
    handler = functools.partial(FixtureSites, directory=folder)
    server = http.server.ThreadingHTTPServer(("127.0.0.1", int(port)), handler)
    server.tls = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    server.tls.load_cert_chain(certificate, key)
    server.serve_forever()


main()
