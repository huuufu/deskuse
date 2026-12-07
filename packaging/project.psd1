@{
    # The GitHub repository, "owner/name". This is the ONE place the slug is set for the
    # packaging scripts. Everything else is derived from it:
    #   release URLs      https://github.com/<owner>/<name>/releases/download/v<version>/<asset>
    #   MCP Registry name io.github.<owner>/<name>
    #   docs URL          https://<owner>.github.io/<name>/   (unless DocsUrl below is set)
    # The release workflow passes ${{ github.repository }} instead, so a release built in a
    # renamed or transferred repository uses the new slug automatically.
    # packaging/README.md lists the files outside packaging/ that also contain the slug.
    Repository = 'huuufu/deskuse'

    # Leave empty to derive https://<owner>.github.io/<name>/. Set it (with a trailing slash)
    # when the docs move to a custom domain; keep it in step with website/site.config.mjs.
    DocsUrl = ''

    # Names that identify the package in each channel. They contain no person's name.
    ProductName       = 'DeskUse'
    Publisher         = 'DeskUse Contributors'
    McpbName          = 'deskuse'
    ScoopAppName      = 'deskuse'
    WingetIdentifier  = 'DeskUse.DeskUse'
    WingetMoniker     = 'deskuse'
}
