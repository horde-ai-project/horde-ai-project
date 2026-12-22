"""Horde mesh video submit node for ComfyUI.

The studio API key is read from the local environment or a local config file.
It is never taken from the workflow graph.
"""

from .nodes import NODE_CLASS_MAPPINGS, NODE_DISPLAY_NAME_MAPPINGS

__all__ = ["NODE_CLASS_MAPPINGS", "NODE_DISPLAY_NAME_MAPPINGS"]
