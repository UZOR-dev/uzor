"""Offline contract checks for time-indexed source evidence."""
import unittest
from stream_events import actor_near, cue_owner, merge_overlay, parse_line
from speech import group_words
from pathlib import Path


class StreamEventTests(unittest.TestCase):
    def test_camera_and_programme_disjoint_pixels(self):
        import numpy as np
        from inspect_people import region_motion
        frames=np.zeros((3,4,8,4),dtype=np.uint8)
        frames[1:,:2,:4,:3]=10
        frames[2,2:,:,:3]=255
        data=region_motion(frames,dict(box=[0,0,.5,.5]))
        self.assertIsNone(data[0])
        self.assertEqual(data[1]["camera"],dict(active=1.,pixels=8,meanDelta=10.))
        self.assertEqual(data[1]["programme"]["active"],0)
        self.assertEqual(data[2]["camera"]["active"],0)
        self.assertAlmostEqual(data[2]["programme"]["active"],2/3,places=4)
        self.assertEqual(region_motion(frames,None),[])

    def test_camera_crop_removes_letterbox(self):
        from face_capture import camera_boxes
        meta=dict(source=dict(streams=[dict(index=1,width=480,height=360)]),video=dict(stream=1),
                  scene=dict(cameraCandidate=dict(box=[.125,0,.375,.5])))
        crop,tile=camera_boxes(meta,"auto")
        self.assertEqual(crop,(0.,0.,.5,.5))
        self.assertEqual(tuple(meta["scene"]["cameraCandidate"]["box"]),tile)
        self.assertEqual(camera_boxes(meta,"0,0,0.5,0.5"),(crop,tile))

    def test_subscriptions_do_not_turn_into_payments_or_chat(self):
        from inspect_chat import normalize,stamp
        now="2026-01-15T11:00:00Z"
        anchor=stamp(now)
        twitch=dict(metadata=dict(subscription_type="channel.subscription.message",message_timestamp=now,message_id="t"),
                    payload=dict(event=dict(user_name="A",cumulative_months=20,message=dict(text="thanks"))))
        yt=dict(id="y",snippet=dict(type="memberMilestoneChatEvent",publishedAt=now,memberMilestoneChatDetails=dict(memberMonth=8)))
        kick=dict(type="channel.subscription.gifts",created_at=now,gifter=dict(username="B"),giftees=[{},{}])
        for provider,row,key,value in [("twitch",twitch,"months",20),("youtube",yt,"months",8),("kick",kick,"count",2)]:
            found,_=normalize([row],provider,100,102,anchor)
            self.assertEqual((found[0]["kind"],found[0][key]),("subscription",value))
            self.assertNotIn("amount",found[0])
        plain=dict(id="m",created_at=now,sender=dict(username="Alice"),content="I just subscribed for 20 months!")
        self.assertEqual(normalize([plain],"kick",100,102,anchor)[0][0]["kind"],"chat")
        self.assertEqual(parse_line("donation","Kai resubscribed for 20 months!")["months"],20)
        self.assertIsNone(parse_line("donation","what if I subscribed?"))


    def test_recover_only_uncovered_turns_on_source_clock(self):
        from inspect_audio import recover
        from types import SimpleNamespace
        def decode(segment,*args):
            start,samples=segment
            self.assertEqual((start,len(samples)),(96000,96000))
            return dict(cues=[dict(start_s=2.,end_s=4.,words=[dict(confidence=.8)]*3)])
        text=dict(engine="faster-whisper",cues=[],withheld=[dict(start_s=4.,end_s=6.)])
        turns=[dict(sourceSample=i*96000,endSample=(i+1)*96000,voice="speaker_1") for i in [1,2]]
        opts=SimpleNamespace(asr_model="model",lang="en",query=None)
        for _ in range(2):recover(text,turns,96000,bytes(192000),opts,decode)
        self.assertEqual(len(text["cues"]),1)
        self.assertEqual(len(text["rescanned"]),1)

    def test_chat_clocks_offsets_dedup_and_public_contributions(self):
        from inspect_chat import normalize,stamp
        anchor=stamp("2026-01-15T11:00:00Z")
        k=dict(created_at="2026-01-15T11:00:01.250Z",id="first",sender=dict(username="sender"),content="hello")
        rows,skipped=normalize([k,k,dict(k,id="last",created_at="2026-01-15T11:00:02Z")],"kick",100,102,anchor)
        self.assertEqual((len(rows),skipped,rows[0]["source_s"]),(1,0,101.25))
        self.assertEqual(normalize([k],"kick",100,102,None),([],1))
        t=dict(content_offset_seconds=101.4,message=dict(bits_spent=50,body="wow"))
        rows,_=normalize([t],"twitch",100,102,None)
        self.assertEqual((rows[0]["currency"],rows[0]["amount"]),("bits","50"))
        y=dict(snippet=dict(publishedAt=k["created_at"],superChatDetails=dict(amountMicros="2500000",currency="USD")))
        rows,_=normalize([y],"youtube",100,102,anchor)
        self.assertEqual((rows[0]["kind"],rows[0]["amount"]),("donation","2.5"))
        item=dict(liveChatTextMessageRenderer=dict(message=dict(runs=[dict(text="three")])))
        log=dict(replayChatItemAction=dict(videoOffsetTimeMsec="101001",actions=[dict(addChatItemAction=dict(item=item))]))
        rows,_=normalize([log],"youtube",100,102,anchor)
        self.assertEqual((rows[0]["source_s"],rows[0]["text"]),(101.001,"three"))

    def test_word_votes_respect_overlap_and_prior_labels(self):
        from inspect_audio import attribute
        labels=["rest","speaker_1","speaker_1","overlap","overlap","speaker_2","speaker_2"]
        words=[dict(start_s=a,end_s=b,text=str(i)) for i,(a,b) in enumerate(
            [(10.,10.02),(10.02,10.06),(10.06,10.1),(10.1,10.14)])]
        verified=dict(speaker="reviewed",start_s=10.,end_s=10.14,words=[dict(words[1])])
        data=dict(cues=[dict(words=words),verified])
        attribute(data,labels,480000)
        self.assertEqual([x.get("voice") for x in data["cues"]],["unknown","speaker_1","overlap","speaker_2",None])
        self.assertNotIn("voice",verified["words"][0])

    def test_spoken_alert_requires_text_evidence_not_just_proximity(self):
        from stream_events import associate
        alert=dict(kind="donation",source_s=3.,text="please check the archive")
        speech=dict(kind="speech",voice="speaker_1",cue=0,frame=90,source_s=3.,text="please check the archive",
                    words=[dict(text="please check the archive",start_s=3.,end_s=5.)])
        answer=dict(kind="speech",voice="speaker_2",cue=1,frame=156,source_s=5.2,text="I did")
        other=dict(alert,text="another unrelated question")
        associate([alert,other,speech,answer])
        self.assertEqual(alert["readAlong"]["voice"],"speaker_1")
        self.assertEqual(alert["responseCandidate"]["causality"],"unknown")
        self.assertNotIn("responseCandidate",other)

    def test_object_tracks_do_not_reuse_one_face_twice(self):
        from inspect_people import assign
        old=[dict(box=[0.,0.,.2,.2],id=7,**{"class":"face"})]
        items=[dict(box=old[0]["box"],**{"class":k}) for k in ("person","face","face")]
        self.assertEqual(assign(items,old,7),9)
        self.assertEqual([x["id"] for x in items],[8,7,9])

    def test_currency_alone_or_a_mention_is_not_an_alert(self):
        for text in ["HP 100", "$9", "donated", "score 5:2"]:
            self.assertIsNone(parse_line("donation",text))
        row = parse_line("donation","Fixture tipped 12.50 USD")
        self.assertEqual((row["amount"],row["currency"]),("12.50","USD"))
        self.assertEqual(parse_line("chat","A_B: 2:30"),dict(author="A_B",text="2:30"))

    def test_scroll_retains_first_timestamp_but_coexisting_repeats_are_distinct(self):
        rows = [dict(index=i,row=k,source_s=i/10,end_s=(i+1)/10,raw="A: yes")
                for i,k in [(3,4),(4,3),(4,4),(19,4)]]
        merged=merge_overlay(rows)
        self.assertEqual([x["source_s"] for x in merged],[.3,.4,1.9])
        self.assertEqual(merged[0]["end_s"],.5)

    def test_competing_partial_speaker_label_leaves_the_line_unattributed(self):
        labels=[dict(author="A",source_s=5.,end_s=10.),
                dict(author="B",source_s=8.,end_s=9.)]
        self.assertEqual(cue_owner(labels,6.,8.),"A")
        self.assertIsNone(cue_owner(labels,6.,8.5))
        self.assertIsNone(cue_owner(labels,7.,10.))
        self.assertIsNone(cue_owner(labels,9.,11.))

    def test_missing_camera_is_not_a_measured_pose(self):
        self.assertIsNone(actor_near({},8))
        data=dict(values=[[0,1]]*48,channels=["lock","jaw"])
        self.assertEqual(actor_near(data,12)["status"],"insufficient")
        data["values"]=[[1,0]]*12+[[1,.5]]*30
        row=actor_near(data,12)
        self.assertEqual(row["peakChange"]["jaw"],dict(delta=.5,frame=12))

    def test_stretched_hypotheses_stay_out_of_quotes_and_coverage(self):
        words=[dict(start=0.,end=3.,word="first",conf=.85),
               dict(start=3.,end=6.,word="second",conf=.7),
               dict(start=7.,end=7.4,word="actual",conf=.9)]
        packet=group_words(words,48000,8*48000,Path("model"),"en",None,"faster-whisper")
        self.assertEqual([c["text"] for c in packet["cues"]],["actual"])
        self.assertEqual(packet["coverage"],[[8.,8.4]])
        self.assertEqual(packet["withheld"][0]["text"],"first second")
        self.assertEqual(packet["withheld"][0]["stretchedWords"],2)
        only=group_words(words[:2],0,8*48000,Path("model"),"en",None,"faster-whisper")
        self.assertEqual((only["status"],only["coverage"]),("no_words",[]))

    def test_word_alignment_retains_source_offset_and_raw_onset(self):
        words=[dict(start=.8,end=1.,word="one",conf=.85,rawStart=0.),
               dict(start=1.5,end=2.,word="two",conf=.92)]
        packet=group_words(words,480000,96000,Path("model"),"en",None,"test")
        self.assertEqual(len(packet["cues"]),2)
        first=packet["cues"][0]["words"][0]
        self.assertEqual(first["source_samples"],[518400,528000])
        self.assertEqual(first["original_start_s"],10.0)
