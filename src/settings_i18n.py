"""Translate explicit settings labels. Keep settings keys and user text intact."""
import os

_MESSAGES = dict(line.split("\t", 1) for line in os.environ.get("LATERSTEP_MESSAGES", "").splitlines() if "\t" in line)


def tr(message):
    return _MESSAGES.get(message, message)
