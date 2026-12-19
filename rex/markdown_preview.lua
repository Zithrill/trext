-- T-Rext for Rex: paste this into ~/.config/rex/init.lua, then run
--   rex config check && rex config reload
--
-- It adds the "Markdown: Preview…" action, binds it to Shift+Cmd+M, and lets
-- Rex bring the viewer back after a restart.

-- Markdown preview ----------------------------------------------------------
-- Shift+Cmd+M (or "Markdown: Preview…" in the command palette) shows a
-- Markdown file with T-Rext in a pane beside the
-- focused one. It reloads as the file changes; q closes it. A window keeps
-- one preview pane: previewing another file reuses it.
--
--   rex do markdown_preview                       -- pick a file
--   rex do markdown_preview file=README.md        -- relative to the pane's directory
--   rex do markdown_preview file=notes.md focus=false
--
-- `offer=true` is for hooks: a pinned viewer keeps its place and lists the
-- file as waiting. `create=false` only updates a preview that is already open.

local TERMINAL = "com.superlogical.terminal"
local SHELL = "com.superlogical.terminal.shell"
local PREVIEW_LABEL = "md: "

-- Lists Markdown files under the directory, newest first.
local FIND_MARKDOWN = [[
find . -maxdepth 4 \( -name '.?*' -o -name node_modules -o -name Library \
  -o -name build -o -name dist -o -name target -o -name Pods \
  -o -name DerivedData -o -name venv -o -name vendor \) -prune \
  -o -type f \( -iname '*.md' -o -iname '*.markdown' -o -iname '*.mdx' \) \
  -exec ls -1t {} + 2>/dev/null | head -500
]]

-- Runs the viewer, or says why it can't and waits so the message can be read.
local RUN_VIEWER = [[
if ! command -v "$1" >/dev/null 2>&1; then
  echo "trext is not installed. See https://github.com/Zithrill/trext"
  echo "Press Return to close."
  read _
  exit 1
fi
exec "$1" --reply-to "$2" "$3"
]]

-- Where the viewer is installed. Actions run in the Rex server, whose PATH
-- is shorter than a shell's, so the usual places are checked by hand.
local function viewer()
  local home = os.getenv("HOME") or ""
  for _, path in ipairs{ home .. "/.local/bin/trext", "/opt/homebrew/bin/trext", "/usr/local/bin/trext" } do
    local f = io.open(path, "r")
    if f ~= nil then
      f:close()
      return path
    end
  end
  return "trext"
end

-- The directory of the program in the pane, falling back to home.
local function pane_dir(block_id)
  local p = rex.block.call(TERMINAL, "process", { block_id = block_id })
  if p ~= nil then
    if p.foreground ~= nil and p.foreground.cwd ~= nil then
      return p.foreground.cwd
    end
    if p.home ~= nil then return p.home end
  end
  return os.getenv("HOME") or "/"
end

local function file_exists(path)
  local f = io.open(path, "r")
  if f == nil then return false end
  f:close()
  return true
end

local function absolute(path, dir)
  if path:sub(1, 2) == "~/" then
    return (os.getenv("HOME") or "") .. path:sub(2)
  end
  if path:sub(1, 1) == "/" then return path end
  return dir .. "/" .. path
end

local function pick_file(dir)
  local r, err = rex.exec({ "sh", "-c", FIND_MARKDOWN }, { cwd = dir, timeout = 10 })
  if r == nil then error("could not list Markdown files: " .. tostring(err), 0) end

  local items = {}
  for line in r.stdout:gmatch("[^\n]+") do
    local path = line:gsub("^%./", "")
    local folder, name = path:match("^(.*)/([^/]+)$")
    items[#items + 1] = {
      id = path,
      title = name or path,
      subtitle = folder,
      icon = "document",
    }
  end

  local choice, why, detail = rex.ui.pick{
    title = "Preview Markdown",
    placeholder = "Filter files, or type a path",
    confirm = "Preview",
    items = items,
    allow_other = true,
  }
  if choice == nil then
    if why == "cancelled" or why == "timeout" then return nil end
    error("could not ask which file to preview: " .. why .. " " .. (detail or ""), 0)
  end
  if type(choice) == "table" then choice = choice.text end
  return choice
end

-- The preview pane already open in the window that holds block_id, if any.
local function existing_preview(block_id)
  local view = rex.session.view{}
  if view == nil then return nil end
  for _, window in ipairs(view.windows or {}) do
    local here, preview = false, nil
    for _, layer in ipairs(window.layers or {}) do
      for _, block in ipairs(layer.blocks or {}) do
        if block.block_id == block_id then here = true end
        if (block.label or ""):sub(1, #PREVIEW_LABEL) == PREVIEW_LABEL then
          preview = block.block_id
        end
      end
    end
    if here then return preview end
  end
  return nil
end

rex.action{
  name = "markdown_preview",
  title = "Markdown: Preview…",
  description = "Show a Markdown file, rendered, in a pane beside this one.",
  category = "Markdown",
  keywords = "md trext render readme",
  args = { file = "string?", focus = "boolean?", offer = "boolean?", create = "boolean?" },
  run = function(ctx, args)
    local dir = pane_dir(ctx.block_id)

    local file = args.file
    if file == nil then
      file = pick_file(dir)
      if file == nil or file == "" then return end
    end
    -- A typed or pasted path can carry stray spaces or a newline.
    file = file:gsub("^%s+", ""):gsub("%s+$", "")
    if file == "" then return end
    local path = absolute(file, dir)
    if not file_exists(path) then error("no such file: " .. path, 0) end

    local label = PREVIEW_LABEL .. (path:match("([^/]+)$") or path)
    local old = existing_preview(ctx.block_id)
    -- A viewer already open in this window shows the new file itself, and
    -- sends comments back to the pane this was run from.
    if old ~= nil then
      local verb = args.offer and "offer" or "open"
      local r = rex.exec({ viewer(), "ctl", "--pane", old, verb, path }, { timeout = 5 })
      if r ~= nil and r.ok then
        if ctx.block_id ~= old then
          rex.exec({ viewer(), "ctl", "--pane", old, "reply", ctx.block_id }, { timeout = 5 })
        end
        if not (r.stdout or ""):find("waiting") then
          rex.session.set_block_label{ block_id = old, label = label }
        end
        if args.focus ~= false then rex.session.focus_block{ block_id = old } end
        return { block_id = old, file = path }
      end
    end
    if args.create == false then return end
    -- Otherwise open a pane, taking the place of a preview that didn't answer.
    local replace = old ~= nil

    local split, err = rex.session.new_split{
      anchor_id = old or ctx.block_id,
      direction = "horizontal",
      side = "after",
      focus = args.focus ~= false,
      layout = rex.layout.block{
        flavor = SHELL,
        label = label,
        options = {
          command = { "sh", "-c", RUN_VIEWER, "markdown-preview", viewer(), ctx.block_id or "", path },
          cwd = path:match("^(.*)/[^/]+$") or dir,
        },
      },
    }
    if err ~= nil then error(err, 0) end

    if replace then
      rex.call("block.close", { session_id = ctx.session_id, block_id = old })
    end
    return { block_id = split.block_ids[1], file = path }
  end,
}

rex.bind("shift+cmd+m", "markdown_preview")

-- After a restart, Rex may bring the viewer back on the same file and line.
-- The rule has to name the installed file: the bare name alone is not matched.
rex.set("resume.trust.trext", {
  command = {
    { "trext", (os.getenv("HOME") or "") .. "/.local/bin/trext" },
    "--line", rex.match.id, rex.match.under("~"),
  },
})
