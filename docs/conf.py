# Configuration file for the Sphinx documentation builder.
#
# For the full list of built-in configuration values, see the documentation:
# https://www.sphinx-doc.org/en/master/usage/configuration.html

import re

# -- Project information -----------------------------------------------------
# https://www.sphinx-doc.org/en/master/usage/configuration.html#project-information

project = "shinqlx"
copyright = "2024, Markus 'ShiN0' Gärtner"
author = "Markus 'ShiN0' Gärtner"

# -- General configuration ---------------------------------------------------
# https://www.sphinx-doc.org/en/master/usage/configuration.html#general-configuration

extensions = [
    "sphinx.ext.autodoc",
    "sphinx.ext.coverage",
    "sphinx.ext.intersphinx",
    "autoapi.extension",
]

# The API reference is written as docstrings in the stubs.
autoapi_dirs = ["../python/shinqlx"]
autoapi_file_patterns = ["*.pyi"]
# python/__init__.py would otherwise make autoapi call the package python.shinqlx.
autoapi_python_use_implicit_namespaces = True
autoapi_generate_api_docs = False
autoapi_add_toctree_entry = False
autodoc_member_order = "bysource"
autodoc_inherit_docstrings = False
python_use_unqualified_type_names = True
# The stubs import each other in cycles, which autoapi reports but resolves well enough.
suppress_warnings = ["autoapi.python_import_resolution"]
nitpick_ignore_regex = [
    ("py:class", r"(shinqlx\._\w+\.)?\w+Kwargs"),
    ("py:class", r"redis\.StrictRedis"),
    ("py:class", r"ExceptHookArgs"),
]

templates_path = ["_templates"]
exclude_patterns = ["_build", "Thumbs.db", ".DS_Store"]

intersphinx_mapping = {
    "python": ("https://docs.python.org/", None),
    "redis": ("https://redis.readthedocs.io/en/stable/", None),
}

# -- Options for HTML output -------------------------------------------------
# https://www.sphinx-doc.org/en/master/usage/configuration.html#options-for-html-output

html_theme = "alabaster"
html_theme_options = {
    "fixed_sidebar": True,
}
html_sidebars = {
    "**": [
        "about.html",
        "localtoc.html",
    ]
}
html_static_path = ["_static"]


highlight_language = "Python"

maximum_signature_line_length = 48

nitpicky = True


def _link_public_name(app, env, node, contnode):
    private_name = node.get("reftarget", "")
    public_name = re.sub(r"^shinqlx\._\w+\.", "shinqlx.", private_name)
    if public_name == private_name:
        return None
    return env.domains["py"].resolve_xref(
        env, node["refdoc"], app.builder, node["reftype"], public_name, node, contnode
    )


def _drop_dict_docstring(app, what, name, obj, options, lines):
    # A TypedDict is a plain dict at runtime, so autodoc finds the docstring of dict.
    if what == "class" and lines and lines[0].startswith("dict() -> new empty dictionary"):
        lines.clear()


def setup(app):
    from docutils import nodes
    from sphinx import addnodes
    from sphinx.util.docutils import SphinxDirective

    class ShinqlxOnly(SphinxDirective):
        has_content = True

        def run(self):
            badge = nodes.container(classes=["shinqlx-only"])
            badge += nodes.inline("shinqlx only", "shinqlx only", classes=["shinqlx-only-label"])
            if self.content:
                self.state.nested_parse(self.content, self.content_offset, badge)
            return [badge]

    class CargoFeature(SphinxDirective):
        required_arguments = 1

        def run(self):
            feature = self.arguments[0]
            link = addnodes.pending_xref(
                "",
                nodes.inline(feature, feature),
                refdomain="std",
                reftype="ref",
                reftarget=f"feature-{feature}",
                refdoc=self.env.docname,
                refexplicit=True,
                refwarn=True,
            )
            label = nodes.inline("", "needs Cargo feature ", classes=["cargo-feature-label"])
            label += link
            badge = nodes.container(classes=["cargo-feature"])
            badge += nodes.paragraph("", "", label)
            return [badge]

    app.add_directive("shinqlx-only", ShinqlxOnly)
    app.add_directive("cargo-feature", CargoFeature)
    app.connect("missing-reference", _link_public_name)
    app.connect("autodoc-process-docstring", _drop_dict_docstring)
    app.add_css_file("shinqlx.css")
    return {"parallel_read_safe": True, "parallel_write_safe": True}
