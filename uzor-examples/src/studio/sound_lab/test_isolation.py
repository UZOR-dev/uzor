"""Signal checks for the 48 kHz extension and the partial-cycle estimator."""
import unittest
import numpy as np
from fixtures import RATE
from isolation import periodic, restore_band
from layers import activity, separate


class Recovery(unittest.TestCase):
    def setUp(self):
        self.t = np.arange(RATE+7)/RATE
        self.support = .04*np.sin(2*np.pi*6750*self.t)
        self.zero = np.zeros_like(self.t)

    def test_silence_and_unassigned_high_tone(self):
        pair = np.stack([self.zero,self.zero],axis=1)
        for x in [self.zero,np.sin(2*np.pi*14000*self.t)]:
            self.assertTrue(np.array_equal(restore_band(x,pair),pair))

    def test_unrelated_tone_during_voice(self):
        pair = np.stack([self.zero,self.support],axis=1)
        tone = .04*np.cos(2*np.pi*11500*self.t)
        recovered = restore_band(self.support+tone,pair)
        inner = slice(1600,-1600)
        self.assertLess(np.std((recovered-pair)[inner]),.0001)

    def test_wide_sibilance_follows_supported_voice(self):
        # The input need not be a multiple of the analysis hop.
        air = sum(.003*np.cos(2*np.pi*f*self.t) for f in range(8300,15100,230))
        pair = np.stack([self.support,self.zero],axis=1)
        source = self.support+air
        inner = slice(1600,-1600)
        for j in [0,1]:
            recovered = restore_band(source,np.roll(pair,j,axis=1))
            self.assertEqual(recovered.shape,pair.shape)
            self.assertLess(np.std((recovered[:,j]-source)[inner]),.01*np.std(air[inner]))
            self.assertLess(np.max(abs(recovered[:,1-j])),1e-8)

    def test_partial_cycle_has_no_padded_votes(self):
        rng = np.random.default_rng(42)
        period = rng.normal(0,.01,(24017,2))
        dry = np.tile(period,(5,1))[:-1234]
        mix = dry.copy()
        mix[:len(period)] += rng.normal(0,.1,period.shape)
        np.testing.assert_allclose(periodic(mix,len(period)),dry,atol=1e-6)

    def test_exclusive_context_is_not_a_second_turn(self):
        class Pair:
            def pair(self,x):
                return np.column_stack([.8*x,.2*x])
        labels = ["speaker_1"]*100+["overlap"]*50+["speaker_2"]*100
        x = .1*np.cos(2*np.pi*315*np.arange(5*RATE)/RATE)
        parts,windows = separate(x,labels,Pair())
        self.assertEqual(windows[0]["status"],"estimated")
        for key,span in [("speaker_2",slice(0,RATE)),("speaker_1",slice(4*RATE,None))]:
            self.assertFalse(np.any(parts[key][span]))
        for key in parts:
            self.assertGreater(np.std(parts[key][2*RATE:3*RATE]),.01)

    def test_brief_closure_and_isolated_click(self):
        y = np.zeros((RATE,2))
        y[2*960:3*960] = .12
        y[20*960:23*960] = .09
        y[25*960:28*960] = .09
        detected = activity(y,join_short_gaps=True)
        self.assertFalse(detected[2])
        self.assertTrue(detected[20:28].all())


if __name__=="__main__":
    unittest.main()
