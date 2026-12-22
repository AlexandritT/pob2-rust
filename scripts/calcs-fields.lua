-- Test-only index of the outputs named in the pinned Calcs tab. A field
-- can occur in several sections but counts only once per build.
local all, sections = {}, {}
local function scan(t, fields)
    for k, v in pairs(t) do
        if type(v) == "table" then
            scan(v, fields)
        elseif (k == "format" or k == "extra") and type(v) == "string" then
            for key in v:gmatch("output:([%w_.:]+)}") do
                fields[key], all[key] = true, true
            end
        end
    end
end
for _, section in ipairs(LoadModule("Modules/CalcSections")) do
    local fields = {}
    scan(section[5], fields)
    table.insert(sections, {name=section[2], fields=fields})
end
assert(next(all), "no Calcs output references found")
return all, sections
