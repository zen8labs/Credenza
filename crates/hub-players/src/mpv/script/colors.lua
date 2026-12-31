-- HDR for a film that has it. mpv writes all others so too on a display that can do that, and the display would
-- change for nothing, with a dark screen each time. An mpv whose user chose something else, or that does not know
-- this, has it as before.
local HINT = "options/target-colorspace-hint"
if mp.get_property(HINT) == "auto" then
    mp.set_property(HINT, "no")
    mp.observe_property("video-params/gamma", "string", function(_, curve)
        -- Nothing is known between two films.
        if curve then
            local is_hdr = curve == "pq" or curve == "hlg"
            mp.set_property(HINT, is_hdr and "auto" or "no")
        end
    end)
end
