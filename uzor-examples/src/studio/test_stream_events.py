"""Offline contract checks for time-indexed source evidence."""
import unittest
from stream_events import actor_near, cue_owner, merge_overlay, parse_line
from speech import group_words
from pathlib import Path


class StreamEventTests(unittest.TestCase):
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
