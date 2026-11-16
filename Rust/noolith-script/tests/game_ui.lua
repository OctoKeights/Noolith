-- The UI as the scripts see it, on a game's own files: windows made by the scripts and read
-- from the game's XML, a dialog derived from CUIScriptWnd with its callbacks, the HUD's custom
-- statics, the keys and the bindings, the texture descriptions and the fonts. Run by both
-- harnesses on a game (see parity-lua.sh); the reports must be the same.

local out = {}
local function say(what, ...)
    local parts = {}
    for i = 1, select("#", ...) do parts[#parts + 1] = tostring((select(i, ...))) end
    out[#out + 1] = what .. ": " .. table.concat(parts, " | ")
end
local function count(...) return select("#", ...) end
local function r4(r) return r and string.format("%.1f %.1f %.1f %.1f", r.x1, r.y1, r.x2, r.y2) end
local function v2(v) return v and string.format("%.1f %.1f", v.x, v.y) end

say("types", type(CUIWindow), type(CUIStatic), type(CUIScriptWnd), type(CScriptXmlInit), type(get_hud), type(ui_events), type(DIK_keys), type(key_bindings))
say("events", ui_events.BUTTON_CLICKED, ui_events.CHECK_BUTTON_SET, ui_events.LIST_ITEM_CLICKED, ui_events.WINDOW_KEY_PRESSED, ui_events.MESSAGE_BOX_YES_CLICKED, ui_events.EDIT_TEXT_COMMIT, ui_events.TAB_CHANGED)
say("keys", DIK_keys.DIK_ESCAPE, DIK_keys.DIK_RETURN, DIK_keys.DIK_A, DIK_keys.DIK_F1, DIK_keys.MOUSE_1, DIK_keys.MOUSE_3, DIK_keys.DIK_NUMPAD0)
say("bindings", key_bindings.kFWD, key_bindings.kBACK, key_bindings.kUSE, key_bindings.kQUIT, key_bindings.kINVENTORY, key_bindings.kSCORES)
say("bound", dik_to_bind(DIK_keys.DIK_W), dik_to_bind(DIK_keys.DIK_ESCAPE), dik_to_bind(DIK_keys.DIK_F), bind_to_dik(key_bindings.kFWD), bind_to_dik(key_bindings.kUSE))
say("argb", GetARGB(255, 255, 0, 0), GetARGB(128, 10, 20, 30), GetARGB(0, 0, 0, 0))
say("fonts", GetFontSmall() ~= nil, GetFontMedium() ~= nil, GetFontLetterica16Russian() ~= nil, GetFontGraffiti22Russian() ~= nil, CGameFont.alLeft, CGameFont.alRight, CGameFont.alCenter)
local tex = GetTextureInfo("ui_inv_slot_disabled", "ui_inv_slot_disabled")
say("texture", tex:get_file_name(), r4(tex:get_rect()), GetTextureName("ui_inv_slot_disabled"), r4(GetTextureRect("ui_inv_slot_disabled")))

-- Plain windows.
local w = CUIWindow()
w:SetWndRect(Frect():set(10, 20, 110, 70))
say("window", r4(w:GetWndRect()), v2(w:GetWndPos()), v2(w:GetWndSize()), w:GetWidth(), w:GetHeight(), w:IsShown(), w:IsEnabled(), w:IsAutoDelete(), w:WindowName())
w:SetWndPos(vector2():set(5, 6))
w:SetWndSize(vector2():set(30, 40))
w:Show(false)
w:Enable(false)
w:SetWindowName("plain")
say("window set", r4(w:GetWndRect()), w:IsShown(), w:IsEnabled(), w:WindowName(), r4(w:GetAbsoluteRect()))
local st = CUIStatic()
st:SetWndRect(Frect():set(0, 0, 50, 20))
st:SetText("hello")
st:SetTextColor(GetARGB(255, 1, 2, 3))
st:SetTextureColor(GetARGB(200, 4, 5, 6))
st:SetStretchTexture(true)
st:SetTextX(3)
st:SetTextY(4)
say("static", st:GetText(), st:GetTextColor(), st:GetTextureColor(), st:GetStretchTexture(), st:GetTextX(), st:GetTextY(), st:GetHeading(), st:TextControl():GetText())
st:TextControl():SetText("lines")
say("lines", st:GetText(), count(st:ClipperOn()), count(st:ClipperOff()))
w:AttachChild(st)
say("attached", st:GetWndRect() and r4(st:GetAbsoluteRect()))
w:DetachChild(st)

local check = CUICheckButton()
check:SetCheck(true)
say("check", check:GetCheck())
local list = CUIListBox()
list:SetWndRect(Frect():set(0, 0, 200, 100))
list:SetItemHeight(18)
local a = list:AddTextItem("first")
local b = list:AddTextItem("second")
say("list", list:GetSize(), list:GetItemHeight(), a:GetTextItem():GetText(), b:GetTextItem():GetText(), list:GetSelectedIndex(), list:GetItemByIndex(1):GetTextItem():GetText())
local item = CUIListBoxItem(22)
item:AddTextField("field", 30)
list:AddExistingItem(item)
say("own item", list:GetSize(), list:GetItemByIndex(2) == item)
list:SetSelectedIndex(1)
say("selected", list:GetSelectedIndex(), list:GetSelectedItem() and list:GetSelectedItem():GetTextItem():GetText())
list:RemoveItem(a)
say("removed", list:GetSize())
list:RemoveAll()
say("removed all", list:GetSize())
local edit = CUIEditBox()
edit:SetText("typed")
say("edit", edit:GetText())
local track = CUITrackBar()
say("track", track:GetCheck(), track:GetIValue())
local progress = CUIProgressBar()
say("progress", progress:GetProgressPos(), progress:GetRange_min(), progress:GetRange_max())
local combo = CUIComboBox()
say("combo", combo:GetText(), combo:GetTextOf(1), combo:CurrentID())
local scroll = CUIScrollView()
local child = CUIStatic()
scroll:AddWindow(child, true)
say("scroll", scroll:GetMinScrollPos(), scroll:GetCurrentScrollPos())
scroll:Clear()

-- A dialog of the scripts' own, read from the game's XML.
class "test_dialog" (CUIScriptWnd)
function test_dialog:__init() super()
    self.clicked = 0
    self.keys = {}
    self:SetWndRect(Frect():set(0, 0, 1024, 768))
    local xml = CScriptXmlInit()
    xml:ParseFile("ui_mm_main.xml")
    self.background = xml:InitStatic("background", self)
    self.button = xml:Init3tButton("background", self)
    self:Register(self.button, "btn_test")
    self:AddCallback("btn_test", ui_events.BUTTON_CLICKED, self.on_button, self)
    self:AddCallback("btn_test", ui_events.BUTTON_DOWN, function() self.down = true end)
    self.shniaga = xml:InitMMShniaga("shniaga_wnd", self)
end
function test_dialog:on_button() self.clicked = self.clicked + 1 end
function test_dialog:OnKeyboard(dik, action)
    self.keys[#self.keys + 1] = dik .. "/" .. action
    return CUIScriptWnd.OnKeyboard(self, dik, action)
end

local d = test_dialog()
say("dialog", d.background ~= nil, r4(d.background:GetWndRect()), d.button ~= nil, d.shniaga ~= nil, d:GetStatic("no_such") == nil, d:GetButton("btn_test") ~= nil)
say("dialog shown", d:IsShown(), d:GetHolder() ~= nil)
d:Dispatch(ui_events.BUTTON_CLICKED, 0)
say("dispatched", d.clicked, tostring(d.down))
say("keyboard", d:OnKeyboard(DIK_keys.DIK_A, ui_events.WINDOW_KEY_PRESSED), table.concat(d.keys, ","))

-- The HUD.
local hud = get_hud()
say("hud", hud ~= nil, hud:GetCustomStatic("no_such_static") == nil)
local cs = hud:AddCustomStatic("main_task", true)
say("custom static", cs ~= nil, cs and cs:wnd() ~= nil, hud:GetCustomStatic("main_task") ~= nil)
if cs then cs.m_endTime = 1234 say("end time", cs.m_endTime) end
hud:RemoveCustomStatic("main_task")
say("removed static", hud:GetCustomStatic("main_task") == nil)
say("hud returns", count(hud:HideActorMenu()), count(hud:HidePdaMenu()))

-- The main menu and the options.
local menu = main_menu.get_main_menu()
say("main menu", menu ~= nil, menu:GetGSVer() ~= nil, menu:GetPlayerName(), menu:GetCDKey(), menu:IsActive())
local options = COptionsManager()
say("options", count(options:SetCurrentValues("mm_opt_video")), count(options:SaveBackupValues("mm_opt_video")), options:IsGroupChanged("mm_opt_video"), options:NeedSystemRestart(), options:NeedVidRestart())
say("tutorials", game.has_active_tutorial(), is_enough_address_space_available())

local text = table.concat(out, "\n") .. "\n"
local path = os.getenv("NOOLITH_LUA_REPORT")
if path then
    local file = io.open(path, "wb")
    file:write(text)
    file:close()
end
return text
