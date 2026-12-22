"""The role's address filter, for the DNS check."""

import ipaddress


def pranata_address(value):
    """The IP address in its canonical spelling, or "" when value is not one."""
    try:
        return ipaddress.ip_address(str(value)).compressed
    except ValueError:
        return ""


class FilterModule:
    def filters(self):
        return {"pranata_address": pranata_address}
